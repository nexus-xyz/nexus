#!/usr/bin/env bash
# Builds the web app into apps/web/dist:
#   index.html, boot.js, vercel.json   fixed names, revalidated on every load
#   assets/nexus_web.<hash>.js         wasm-bindgen's JavaScript glue
#   assets/nexus_web_bg.<hash>.wasm    the app
#   assets/fonts/<name>.<hash>.ttf     fallback fonts, fetched on first need (fonts/, src/fonts.rs)
# The hash is the file's content hash, so a file under assets/ never changes and its host caches it for a year
# (vercel.json). boot.js names the current hashes; it is the only entry point a page loads.
# Needs the wasm32-unknown-unknown target and wasm-bindgen-cli at the version Cargo.lock pins (README.md).
# Usage: apps/web/scripts/build.sh [--dev]
set -euo pipefail
here="$(cd "$(dirname "$0")/.." && pwd)"
root="$(cd "$here/../.." && pwd)"
profile=web
[[ "${1:-}" == "--dev" ]] && profile=dev
out_dir=$([[ $profile == dev ]] && echo debug || echo web)
target_dir="${CARGO_TARGET_DIR:-$root/target}"

# The version Cargo.lock pins: the line after `name = "wasm-bindgen"`. Plain bash, no awk or sed.
want=""
found=""
while IFS= read -r line; do
  if [[ -n $found ]]; then want=${line#version = \"}; want=${want%\"}; break; fi
  [[ $line == 'name = "wasm-bindgen"' ]] && found=1
done < "$root/Cargo.lock"
have=$(wasm-bindgen --version 2>/dev/null || true)
have=${have#wasm-bindgen }
have=${have%% *}
if [[ "$have" != "$want" ]]; then
  echo "wasm-bindgen-cli $want is needed (found: ${have:-none}): cargo install wasm-bindgen-cli --version $want --locked" >&2
  exit 1
fi

cargo build --locked --profile "$profile" --target wasm32-unknown-unknown -p nexus-web-gpui --manifest-path "$root/Cargo.toml"
rm -rf "$here/dist"
mkdir -p "$here/dist/assets"
work="$here/dist/.work"
# Release builds drop the function-name table (about 7 MB); dev builds keep it for readable panics.
strip_names=()
[[ $profile == web ]] && strip_names=(--remove-name-section --remove-producers-section)
wasm-bindgen --target web --no-typescript --out-dir "$work" --out-name nexus_web "${strip_names[@]}" \
  "$target_dir/wasm32-unknown-unknown/$out_dir/nexus_web_gpui.wasm"
# No wasm-opt: it shrinks the raw file but grows the brotli one that people download (README.md, Loading).

# The first 16 hex digits of the file's SHA-256.
hash() {
  local sum
  if command -v sha256sum >/dev/null; then sum=$(sha256sum "$1"); else sum=$(shasum -a 256 "$1"); fi
  echo "${sum:0:16}"
}
js="assets/nexus_web.$(hash "$work/nexus_web.js").js"
wasm="assets/nexus_web_bg.$(hash "$work/nexus_web_bg.wasm").wasm"
mv "$work/nexus_web.js" "$here/dist/$js"
mv "$work/nexus_web_bg.wasm" "$here/dist/$wasm"
rm -rf "$work"

# Fill in the hashed names. Plain bash string replacement, no sed.
fill() {
  local text
  text=$(<"$1")
  text=${text//__NEXUS_JS__/$js}
  text=${text//__NEXUS_WASM__/$wasm}
  printf '%s\n' "$text" > "$2"
}
fill "$here/web/boot.js" "$here/dist/boot.js"
fill "$here/web/index.html" "$here/dist/index.html"
cp "$here/web/vercel.json" "$here/dist/"
mkdir -p "$here/dist/assets/fonts"
cp "$here"/fonts/*.ttf "$here/fonts/OFL.txt" "$here/dist/assets/fonts/"
size=$(du -h "$here/dist/$wasm")
echo "built $here/dist (${size%%[[:space:]]*} of WebAssembly)"
