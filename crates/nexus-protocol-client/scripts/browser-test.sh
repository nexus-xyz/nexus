#!/usr/bin/env bash
# Runs the client's browser tests in headless Chrome, against the fake server on this computer.
# Needs the wasm32-unknown-unknown target, wasm-bindgen-cli at the version Cargo.lock pins, and a chromedriver on PATH
# or in CHROMEDRIVER. CHROME names a browser that chromedriver does not find itself.
# Usage: crates/nexus-protocol-client/scripts/browser-test.sh
set -euo pipefail
cd "$(dirname "$0")/../../.."

port="${NEXUS_FAKE_PORT:-7431}"
export NEXUS_FAKE_SERVER="ws://127.0.0.1:$port"
export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUNNER=wasm-bindgen-test-runner
work="$(mktemp -d)"
server=""
trap '[[ -n $server ]] && kill "$server" 2>/dev/null; rm -rf "$work"' EXIT

if [[ -n "${CHROME:-}" ]]; then
  printf '{"goog:chromeOptions": {"binary": "%s"}}' "$CHROME" > "$work/webdriver.json"
  export WASM_BINDGEN_TEST_WEBDRIVER_JSON="$work/webdriver.json"
fi

cargo build --locked -p nexus-protocol-fake --example serve
"${CARGO_TARGET_DIR:-target}/debug/examples/serve" "$port" &
server=$!
for _ in {1..50}; do
  (: < "/dev/tcp/127.0.0.1/$port") 2>/dev/null && break
  # The server ended: its port is taken.
  kill -0 "$server"
  sleep 0.1
done

cargo test --locked --target wasm32-unknown-unknown -p nexus-protocol-client -p nexus-desktop-protocol --test browser
