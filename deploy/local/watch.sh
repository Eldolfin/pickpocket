#!/usr/bin/env bash
# Keep the local instance on the latest master: run deploy.sh every $VTT_POLL seconds.
# Installed as a launchd agent by install.sh.
export PATH="/opt/homebrew/bin:/usr/local/bin:$HOME/.nix-profile/bin:/usr/bin:/bin:/usr/sbin:/sbin"
here=$(cd "$(dirname "$0")" && pwd)
while true; do
  if docker info >/dev/null 2>&1 || { colima start >/dev/null 2>&1 && docker info >/dev/null 2>&1; }; then
    "$here/deploy.sh" || true
  else
    echo "$(date '+%F %T') docker not available"
  fi
  sleep "${VTT_POLL:-30}"
done
