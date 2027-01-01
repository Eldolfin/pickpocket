#!/bin/sh
# Succeeds when traffic through the proxy really leaves through WARP.
curl -fsS -m 10 -x socks5h://127.0.0.1:1080 https://www.cloudflare.com/cdn-cgi/trace 2>/dev/null \
    | grep -q '^warp=on'
