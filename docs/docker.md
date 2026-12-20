# Docker image

`ghcr.io/eldolfin/video-to-tab` runs the web UI (`video-to-tab serve`) with
everything it needs: ffmpeg, tesseract with its English data, yt-dlp and deno (which
yt-dlp needs for YouTube). Built for `linux/amd64` by
[`.github/workflows/docker.yml`](../.github/workflows/docker.yml): pushed to GHCR from
`master` (`latest` and `sha-<commit>`) and from `v*` tags; pull requests only build it
and smoke-test it.

    docker run -p 8737:8737 -v ./work:/work ghcr.io/eldolfin/video-to-tab

then open http://localhost:8737. Build it yourself with `docker build -t video-to-tab .`.

## Volumes

- `/work`: the songs (the server's work directory).
- `/cache`: `$XDG_CACHE_HOME`, i.e. yt-dlp's cache (and `video-to-tab`'s). Optional,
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

## Command line

The arguments replace `serve --no-browser -o /work`, so the command-line pipeline
works too:

    docker run --rm -v ./work:/work ghcr.io/eldolfin/video-to-tab https://youtu.be/K643ZIiG-18 -o /work
