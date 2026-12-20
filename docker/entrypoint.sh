#!/bin/sh
# Container entrypoint: keeps yt-dlp up to date (YouTube breaks old versions often),
# then runs video-to-tab with the given arguments (default: `serve --no-browser -o /work`,
# listening on $VTT_HOST:$VTT_PORT).
set -e

if [ "$1" = "serve" ] && [ "${VTT_YTDLP_UPDATE:-1}" != "0" ]; then
    # Best effort: needs network access and write access to the yt-dlp binary.
    yt-dlp --update-to stable 2>&1 | sed 's/^/yt-dlp: /' || true
fi

exec video-to-tab "$@"
