#!/usr/bin/env bash
# Runs the Maestro flows (apps/mobile/.maestro) on the booted Android emulator or iOS Simulator, as CI does
# (.github/workflows/mobile.yml). Needs the app installed, Metro on :8081, and the fake Gateway on 127.0.0.1:8787 with
# FAKE_GATEWAY_KEY=nxk_aaaaaaaaaa (test-gateway/fake-gateway.mjs). Runs every folder, then fails if any flow failed.
#
#   apps/mobile/scripts/e2e.sh android|ios <application id> <report folder>
set -u
platform=${1:?android or ios} app=${2:?application id} out=${3:?report folder}
flows=apps/mobile/.maestro
mkdir -p "$out"
failed=0

# run <report name> <flow folder> [more maestro options]
run() {
  local name=$1 folder=$2
  shift 2
  echo "::group::maestro $name ($platform)"
  maestro test -e APP_ID="$app" "$@" --format junit --output "$out/$name.xml" --test-output-dir "$out/$name" "$folder" || failed=1
  echo "::endgroup::"
}

run signed-out "$flows"
run test-gateway "$flows/test-gateway" -e GATEWAY_URL=http://127.0.0.1:8787 -e API_KEY=nxk_aaaaaaaaaa
if [ "$platform" = android ]; then
  # With Chrome off, nothing on the emulator can show the sign-in sheet.
  adb shell pm disable-user --user 0 com.android.chrome
  run no-browser "$flows/no-browser"
  adb shell pm enable com.android.chrome
fi
exit "$failed"
