#!/usr/bin/env bash
# One-time setup of the local always-on instance (macOS + Colima):
# Swarm mode, a launchd agent running watch.sh (starts at login, restarts if it dies).
set -euo pipefail
export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.nix-profile/bin:/usr/bin:/bin"
DATA=${VTT_DATA:-$HOME/.local/share/video-to-tab}
mkdir -p "$DATA"
# the watcher runs from its own copy of these scripts, not from a checkout that moves
mkdir -p "$DATA/bin" && cp "$(dirname "$0")"/{deploy.sh,watch.sh} "$DATA/bin/"

docker info >/dev/null 2>&1 || colima start --cpu 4 --memory 4
docker buildx version >/dev/null 2>&1 || { echo "needs docker-buildx (brew install docker-buildx, then link it into ~/.docker/cli-plugins)" >&2; exit 1; }
[ "$(docker info --format '{{.Swarm.LocalNodeState}}')" = active ] || docker swarm init >/dev/null

label=com.eldolfin.video-to-tab.deploy
plist=$HOME/Library/LaunchAgents/$label.plist
cat > "$plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
  <key>Label</key><string>$label</string>
  <key>ProgramArguments</key><array><string>/bin/bash</string><string>$DATA/bin/watch.sh</string></array>
  <key>EnvironmentVariables</key><dict><key>HOME</key><string>$HOME</string><key>VTT_DATA</key><string>$DATA</string></dict>
  <key>RunAtLoad</key><true/>
  <key>KeepAlive</key><true/>
  <key>StandardOutPath</key><string>$DATA/deploy.log</string>
  <key>StandardErrorPath</key><string>$DATA/deploy.log</string>
</dict></plist>
PLIST
launchctl bootout "gui/$(id -u)/$label" 2>/dev/null || true
launchctl bootstrap "gui/$(id -u)" "$plist"
echo "installed: logs in $DATA/deploy.log, app on http://localhost:${VTT_PORT:-8737}"
