# Cloudflare WARP as a SOCKS5 proxy on :1080, without privileges (no tun device):
# wgcf registers a free WARP device, wireproxy runs its WireGuard tunnel in userspace.
FROM debian:trixie-slim
ARG TARGETARCH
ARG WGCF_VERSION=2.3.1
ARG WIREPROXY_VERSION=1.1.3
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl tini \
    && rm -rf /var/lib/apt/lists/*
RUN set -eu; cd /tmp; \
    case "${TARGETARCH:-$(dpkg --print-architecture)}" in \
        amd64) arch=amd64 \
            wgcf_sum=4fb7a136aa470ece11d17949c7db07b040ec9c604742dc8680bcf1889f85d0c8 \
            wireproxy_sum=e88c1d090740373fc606c1bafd81d9a5eadc642cce5667616e20e9d7a444f51c ;; \
        arm64) arch=arm64 \
            wgcf_sum=710ab2d8ac145d81a4cf0c11bdb0e05914f77ae2a45f67b87e718d84b4cb7301 \
            wireproxy_sum=370e00bd2167960d1ecd1c3c1439715bbaa94a0a110a2040468670c9af6021b6 ;; \
        *) echo "unsupported architecture" >&2; exit 1 ;; \
    esac; \
    curl -fsSL -o wgcf "https://github.com/ViRb3/wgcf/releases/download/v${WGCF_VERSION}/wgcf_${WGCF_VERSION}_linux_${arch}"; \
    curl -fsSL -o wireproxy.tar.gz "https://github.com/windtf/wireproxy/releases/download/v${WIREPROXY_VERSION}/wireproxy_linux_${arch}.tar.gz"; \
    printf '%s  wgcf\n%s  wireproxy.tar.gz\n' "$wgcf_sum" "$wireproxy_sum" | sha256sum -c -; \
    tar xzf wireproxy.tar.gz wireproxy; \
    install -m 755 wgcf wireproxy /usr/local/bin/; \
    rm -f wgcf wireproxy wireproxy.tar.gz
COPY entrypoint.sh /usr/local/bin/warp-entrypoint
COPY check.sh /usr/local/bin/warp-check
COPY fetch-plugin.sh /usr/local/bin/fetch-plugin
RUN chmod 755 /usr/local/bin/warp-entrypoint /usr/local/bin/warp-check /usr/local/bin/fetch-plugin
VOLUME ["/data"]
EXPOSE 1080
ENTRYPOINT ["tini", "--", "warp-entrypoint"]
