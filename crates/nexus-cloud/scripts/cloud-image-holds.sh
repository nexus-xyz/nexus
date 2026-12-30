#!/bin/sh
# Runs ON the machine whose disk is about to be saved, sent by cloud-image.sh and cloud-image-release.sh. Fails, and
# names what it found, when the home folder holds a secret or a host's state, or lacks a tool the image is for.
#
# Each of these appears only when something signed in or a host ran here; any one in the image would be copied into
# every person's machine.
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
