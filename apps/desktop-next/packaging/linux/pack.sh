#!/usr/bin/env bash
# The package that today's app on Linux updates to and that the install script unpacks: one folder with the AppImage in it.
#
#   pack.sh <Nexus….AppImage> <version> <out folder>
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
name="nexus-desktop-$2-linux-x86_64"
mkdir "$work/$name"
install -m 755 "$1" "$work/$name/Nexus.AppImage"
install -m 755 "$here/nexus-desktop-gpui" "$here/install.sh" "$work/$name/"
install -m 644 "$here/nexus-desktop-gpui.desktop" "$work/$name/"
install -m 644 "$here/../../build/icon.png" "$work/$name/nexus-desktop-gpui.png"
install -m 644 "$here/../../NOTICE" "$work/$name/NOTICE"
# The AppImage is packed already. A strong setting would take minutes for nothing.
tar -C "$work" -c "$name" | xz -1 -T0 > "$3/$name.tar.xz"
echo "$3/$name.tar.xz"
