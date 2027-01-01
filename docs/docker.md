# Docker image

The Docker image runs the web UI (`pickpocket serve`) with
everything it needs: ffmpeg, tesseract with its English data, yt-dlp and deno (which
yt-dlp needs for YouTube). Build it from the repository:

    docker build -t pickpocket .
    docker run -p 8737:8737 -v ./work:/work pickpocket

then open http://localhost:8737.

## Volumes

- `/work`: the songs (the server's work directory).
- `/cache`: `$XDG_CACHE_HOME`, i.e. yt-dlp's cache (and `pickpocket`'s). Optional,
  e.g. `-v vtt-cache:/cache`.

The container runs as root by default so that a bind mount Docker creates works
out of the box; to run as your user instead, add `--user "$(id -u):$(id -g)"` (the
directories you mount must then be writable by that user, and yt-dlp can't update
itself, see below).

## Settings (environment variables)

| Variable | Default in the image | |
| --- | --- | --- |
| `VTT_HOST` | `0.0.0.0` | address to listen on (`serve --host`; outside Docker the default is `127.0.0.1`) |
| `VTT_PORT` | `8737` | port (`serve --port`) |
| `VTT_YTDLP_UPDATE` | `1` | `0` to skip the `yt-dlp --update-to stable` run at start (YouTube breaks old yt-dlp versions often) |
| `VTT_OCR` | (tesseract) | OCR engine |
| `RUST_LOG` | `warn` | e.g. `info` for stage timings |

To only expose it on one interface of the host (e.g. a VPN's), publish the port on
that address: `-p 100.64.0.2:8737:8737`. With `--network host`, set `VTT_HOST`
to that address instead.

## YouTube refusing the server

On a cloud host, YouTube may answer every download with "Sign in to confirm you're not
a bot". [deploy/youtube](../deploy/youtube/README.md) is a Compose override that gets
past it without cookies (a Cloudflare WARP proxy and a proof-of-origin token provider
for yt-dlp).

## Command line

The arguments replace `serve --no-browser -o /work`, so the command-line pipeline
works too:

    docker run --rm -v ./work:/work pickpocket https://youtu.be/K643ZIiG-18 -o /work
