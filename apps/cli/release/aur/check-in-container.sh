#!/usr/bin/env bash
# Root writes the logs; only makepkg runs as builder.
# shellcheck disable=SC2024
# check-arch.sh runs this inside archlinux:base-devel, with the rendered packages at /pkgs.
set -euo pipefail

# pacman's download sandbox (seccomp, Landlock) fails under emulation, such as x86_64 Docker on an arm Mac.
sed -i '/^\[options\]/a DisableSandbox' /etc/pacman.conf
pacman -Syu --noconfirm --needed namcap > /dev/null
useradd -m builder
echo 'builder ALL=(ALL) NOPASSWD: ALL' > /etc/sudoers.d/builder

for src in /pkgs/*/; do
  name="$(basename "$src")"
  echo "== $name"
  work="/home/builder/$name"
  cp -r "$src" "$work"
  chown -R builder: "$work"
  cd "$work"

  sudo -u builder makepkg --printsrcinfo > /tmp/srcinfo
  diff -u .SRCINFO /tmp/srcinfo && echo ".SRCINFO matches makepkg --printsrcinfo"

  sudo -u builder makepkg -s --noconfirm > /tmp/build.log 2>&1 || { cat /tmp/build.log; exit 1; }
  pkg="$(ls ./*.pkg.tar.zst)"
  echo "built $pkg"

  echo "-- namcap PKGBUILD"
  namcap PKGBUILD
  echo "-- namcap $pkg"
  namcap "$pkg" | tee /tmp/namcap
  if grep -q ' E: ' /tmp/namcap; then
    echo "namcap reported an error" >&2
    exit 1
  fi

  pacman -U --noconfirm "$pkg" > /dev/null
  nexus --version
  pacman -R --noconfirm "$name" > /dev/null
  echo "ok $name"
done
