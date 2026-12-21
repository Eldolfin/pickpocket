# syntax=docker/dockerfile:1
#
# video-to-tab web UI with everything it needs at runtime: ffmpeg, tesseract (+ eng
# data), yt-dlp and deno (for YouTube's JavaScript challenges).
#
#   docker run -p 8737:8737 -v ./work:/work ghcr.io/eldolfin/video-to-tab
#
# See docs/docker.md.

ARG DEBIAN=trixie

# ---------------------------------------------------------------- build
FROM rust:1-${DEBIAN} AS build
# `dist` (thin LTO) for published images; `release` links much faster for local deploys
ARG PROFILE=dist
# the commit being built, shown in the UI (there's no .git in the build context)
ARG VTT_COMMIT= VTT_COMMIT_SUBJECT= VTT_COMMIT_DATE=
RUN apt-get update \
    && apt-get install -y --no-install-recommends libtesseract-dev libleptonica-dev pkg-config \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# The front-end is prebuilt and committed in crates/vtt-server/web (no Node needed).
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --locked --profile ${PROFILE} -p vtt-cli \
    && cp target/${PROFILE}/video-to-tab /usr/local/bin/video-to-tab

# ---------------------------------------------------------------- deno
FROM denoland/deno:bin AS deno

# ---------------------------------------------------------------- runtime
FROM debian:${DEBIAN}-slim
ARG TARGETARCH
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates curl ffmpeg tesseract-ocr tesseract-ocr-eng tini \
    && rm -rf /var/lib/apt/lists/*
# yt-dlp: the standalone release (updated on start, see docker/entrypoint.sh)
RUN case "${TARGETARCH:-amd64}" in \
        amd64) asset=yt-dlp_linux ;; \
        arm64) asset=yt-dlp_linux_aarch64 ;; \
        *) echo "unsupported architecture ${TARGETARCH}" >&2; exit 1 ;; \
    esac \
    && curl -fsSL -o /usr/local/bin/yt-dlp "https://github.com/yt-dlp/yt-dlp/releases/latest/download/$asset" \
    && chmod 755 /usr/local/bin/yt-dlp \
    && yt-dlp --version
COPY --from=deno /deno /usr/local/bin/deno
COPY --from=build /usr/local/bin/video-to-tab /usr/local/bin/video-to-tab
COPY docker/entrypoint.sh /usr/local/bin/docker-entrypoint.sh

# Songs in /work; yt-dlp's cache (and video-to-tab's) in /cache. Both are meant to be
# volumes.
ENV XDG_CACHE_HOME=/cache \
    VTT_HOST=0.0.0.0 \
    VTT_PORT=8737 \
    VTT_YTDLP_UPDATE=1
RUN mkdir -p /work /cache && chmod 777 /work /cache
VOLUME ["/work", "/cache"]
WORKDIR /work
EXPOSE 8737

ENTRYPOINT ["tini", "--", "docker-entrypoint.sh"]
CMD ["serve", "--no-browser", "-o", "/work"]
