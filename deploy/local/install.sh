#!/usr/bin/env bash
# One-time setup of the local always-on instance (macOS + Colima):
# Swarm mode, a launchd agent running watch.sh (starts at login, restarts if it dies).
set -euo pipefail
export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.nix-profile/bin:/usr/bin:/bin"
here=$(cd "$(dirname "$0")" && pwd)
DATA=${VTT_DATA:-$HOME/.local/share/pickpocket}
REPO=${VTT_REPO:-git@github.com:Eldolfin/pickpocket.git}
STACK=${VTT_STACK:-vtt}
die() { echo "$*" >&2; exit 1; }

# the instance installed under the project's former name, moved over below
OLD_DATA=$HOME/.local/share/video-to-tab
OLD_LABEL=com.eldolfin.video-to-tab.deploy
migrate=
if [ -z "${VTT_DATA:-}" ] && [ -d "$OLD_DATA" ]; then
  migrate=1
  [ ! -e "$DATA" ] || die "both $OLD_DATA and $DATA exist: merge them by hand, then run this again"
fi

# check everything before touching the running instance
docker info >/dev/null 2>&1 || colima start --cpu 4 --memory 4
docker buildx version >/dev/null 2>&1 || die "needs docker-buildx (brew install docker-buildx, then link it into ~/.docker/cli-plugins)"
[ "$(docker info --format '{{.Swarm.LocalNodeState}}')" = active ] || docker swarm init >/dev/null
git ls-remote "$REPO" HEAD >/dev/null || die "can't reach $REPO"

# stop the old watcher, and rename its plist so launchd doesn't load it again
old_plist=$HOME/Library/LaunchAgents/$OLD_LABEL.plist
launchctl bootout "gui/$(id -u)/$OLD_LABEL" 2>/dev/null || true
for _ in $(seq 30); do
  launchctl print "gui/$(id -u)/$OLD_LABEL" >/dev/null 2>&1 || break
  sleep 1
done
! launchctl print "gui/$(id -u)/$OLD_LABEL" >/dev/null 2>&1 || die "the old watcher ($OLD_LABEL) is still running"
[ ! -f "$old_plist" ] || mv "$old_plist" "$old_plist.disabled"

if [ -n "$migrate" ]; then
  # nothing may be writing to the songs while they move
  if docker service inspect "${STACK}_app" >/dev/null 2>&1; then
    docker service scale "${STACK}_app=0" >/dev/null
    running() { docker ps -q --filter "label=com.docker.swarm.service.name=${STACK}_app"; }
    for _ in $(seq 60); do [ -z "$(running)" ] && break; sleep 1; done
    [ -z "$(running)" ] || die "the app is still running: run this again once it has stopped"
  fi
  mv "$OLD_DATA" "$DATA"
  echo "moved $OLD_DATA to $DATA"
fi

mkdir -p "$DATA/work" "$DATA/status"
# the watcher runs from its own copy of these scripts, not from a checkout that moves
mkdir -p "$DATA/bin" && cp "$here"/{deploy.sh,watch.sh} "$DATA/bin/"
[ ! -d "$DATA/src/.git" ] || git -C "$DATA/src" remote set-url origin "$REPO"

# bring the last healthy version back at once, under the new names; the watcher then
# builds the latest one
good=$(cat "$DATA/good" 2>/dev/null || true)
if [[ $good == video-to-tab:* ]] && docker image inspect "$good" >/dev/null 2>&1; then
  image=pickpocket:${good#video-to-tab:}
  docker tag "$good" "$image"
  if VTT_NGINX_HASH=$(shasum "$here/nginx.conf" | cut -c1-12) VTT_IMAGE=$image VTT_DATA=$DATA \
    docker stack deploy --detach=false --resolve-image never -c "$here/stack.yml" "$STACK" >/dev/null; then
    echo "$image" > "$DATA/good"
  else
    echo "could not restart $image; the watcher will build the latest version" >&2
  fi
fi

label=com.eldolfin.pickpocket.deploy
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
