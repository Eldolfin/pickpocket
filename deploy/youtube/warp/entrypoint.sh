#!/bin/sh
# Cloudflare WARP as a SOCKS5 proxy on :1080.
#
# The WARP registration lives in /data (a volume). It's made on first start and made
# again, by itself, if the tunnel stays dead while the network is otherwise fine (a
# registration Cloudflare dropped). The container exits when the tunnel is down for
# good, and Docker's restart policy starts it again.
set -eu
cd /data

CHECK_EVERY=${WARP_CHECK_EVERY:-60}   # seconds between tunnel checks
MAX_FAILS=${WARP_MAX_FAILS:-5}        # failed checks in a row before restarting
MAX_STRIKES=${WARP_MAX_STRIKES:-3}    # such restarts in a row before registering again

log() { echo "warp: $*"; }
# the network works without the tunnel (so a dead tunnel is the tunnel's fault)
online() { curl -fsS -m 10 -o /dev/null https://www.cloudflare.com/cdn-cgi/trace 2>/dev/null; }

if [ ! -s wgcf-account.toml ] || [ ! -s wgcf-profile.conf ]; then
    log "registering a WARP device"
    rm -f wgcf-account.toml wgcf-profile.conf strikes
    if ! { wgcf register --accept-tos && wgcf generate; } >/tmp/wgcf.log 2>&1; then
        tail -n 5 /tmp/wgcf.log
        rm -f wgcf-account.toml wgcf-profile.conf
        log "registration failed, trying again in 5 minutes"
        sleep 300
        exit 1
    fi
fi

cat > /tmp/wireproxy.conf <<EOF
WGConfig = /data/wgcf-profile.conf

[Socks5]
BindAddress = 0.0.0.0:1080
EOF
wireproxy -s -c /tmp/wireproxy.conf &
pid=$!
trap 'kill "$pid" 2>/dev/null; exit 0' TERM INT

# first check soon, so that a broken tunnel shows quickly
sleep 3 & wait $!
fails=0
announced=
while kill -0 "$pid" 2>/dev/null; do
    if warp-check; then
        [ -n "$announced" ] || log "tunnel up, SOCKS5 proxy on :1080"
        announced=1
        fails=0
        rm -f strikes
    elif online; then
        fails=$((fails + 1))
        log "tunnel check failed ($fails/$MAX_FAILS)"
    fi # else: no network at all, nothing to conclude about the tunnel
    if [ "$fails" -ge "$MAX_FAILS" ]; then
        strikes=$(($(cat strikes 2>/dev/null || echo 0) + 1))
        if [ "$strikes" -ge "$MAX_STRIKES" ]; then
            log "tunnel dead after $strikes restarts: dropping the registration"
            rm -f wgcf-account.toml wgcf-profile.conf strikes
        else
            echo "$strikes" > strikes
            log "tunnel dead, restarting ($strikes/$MAX_STRIKES)"
        fi
        kill "$pid" 2>/dev/null || true
        exit 1
    fi
    sleep "$CHECK_EVERY" & wait $!
done
log "wireproxy exited"
exit 1
