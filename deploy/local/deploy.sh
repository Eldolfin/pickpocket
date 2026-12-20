#!/usr/bin/env bash
# Build a commit of master into an image and roll it out to the local stack (blue/green,
# automatic rollback). Does nothing if that commit is already deployed.
#
#   deploy/local/deploy.sh          # latest origin/master
#   deploy/local/deploy.sh <sha>    # a given commit (e.g. to go back)
set -euo pipefail
export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.nix-profile/bin:/usr/bin:/bin:/usr/sbin:/sbin"

DATA=${VTT_DATA:-$HOME/.local/share/video-to-tab}
REPO=${VTT_REPO:-git@github.com:Eldolfin/video-to-tab.git}
STACK=${VTT_STACK:-vtt}
SRC=$DATA/src
log() { echo "$(date '+%F %T') $*"; }

mkdir -p "$DATA/work"
[ -d "$SRC/.git" ] || git clone -q "$REPO" "$SRC"
git -C "$SRC" fetch -q origin master
sha=$(git -C "$SRC" rev-parse "${1:-origin/master}")
short=${sha:0:12}
image="video-to-tab:$short"

current=$(docker service inspect "${STACK}_app" --format '{{.Spec.TaskTemplate.ContainerSpec.Image}}' 2>/dev/null || true)
if [ "${current%%@*}" = "$image" ]; then exit 0; fi
# a commit that failed once isn't retried automatically (pass its sha to force it)
if [ -z "${1:-}" ] && [ -f "$DATA/failed/$sha" ]; then exit 0; fi
mkdir -p "$DATA/failed"

log "building $image ($(git -C "$SRC" log -1 --format=%s "$sha"))"
git -C "$SRC" checkout -q --detach "$sha"
# BuildKit (docker-buildx) is required: the Dockerfile uses cache mounts
if ! DOCKER_BUILDKIT=1 docker build --progress=plain --build-arg PROFILE=release -t "$image" "$SRC" >"$DATA/build.log" 2>&1; then
  log "FAILED: build of $image (see $DATA/build.log), keeping ${current:-nothing}"
  touch "$DATA/failed/$sha"
  exit 1
fi

log "deploying $image (was ${current:-nothing})"
# the stack file comes from the commit being deployed
# configs are immutable: a new name whenever nginx.conf changes
VTT_NGINX_HASH=$(shasum "$SRC/deploy/local/nginx.conf" | cut -c1-12) \
VTT_IMAGE=$image VTT_DATA=$DATA docker stack deploy --detach=false --resolve-image never -c "$SRC/deploy/local/stack.yml" "$STACK" >/dev/null || true

now=$(docker service inspect "${STACK}_app" --format '{{.Spec.TaskTemplate.ContainerSpec.Image}}')
state=$(docker service inspect "${STACK}_app" --format '{{if .UpdateStatus}}{{.UpdateStatus.State}}{{end}}')
healthy() { curl -fsS -m 5 -o /dev/null "http://127.0.0.1:${VTT_PORT:-8737}/api/songs"; }
if [ "${now%%@*}" = "$image" ] && [ "$state" != "rollback_completed" ] && [ "$state" != "paused" ] && healthy; then
  log "deployed $image"
  echo "$image" > "$DATA/good"
  # keep the previous images (for `deploy.sh <sha>`), drop older ones
  docker image ls video-to-tab --format '{{.Tag}}' | tail -n +4 | xargs -I{} docker image rm -f video-to-tab:{} >/dev/null 2>&1 || true
else
  log "FAILED: $image unhealthy, rolled back to ${now} ($state)"
  touch "$DATA/failed/$sha"
  # Swarm's rollback goes to the previous spec, which isn't always the last good one:
  # make sure the last image known to be healthy is what runs
  good=$(cat "$DATA/good" 2>/dev/null || true)
  if [ -n "$good" ] && { [ "${now%%@*}" != "$good" ] || ! healthy; }; then
    log "restoring $good"
    VTT_NGINX_HASH=$(shasum "$SRC/deploy/local/nginx.conf" | cut -c1-12) \
    VTT_IMAGE=$good VTT_DATA=$DATA docker stack deploy --detach=false --resolve-image never -c "$SRC/deploy/local/stack.yml" "$STACK" >/dev/null || true
  fi
  exit 1
fi
