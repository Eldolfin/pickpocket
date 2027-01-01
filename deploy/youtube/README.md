# YouTube access from a server

YouTube refuses video requests from many cloud addresses ("Sign in to confirm you're
not a bot"), whatever the client. Cookies of a signed-in browser get past it for a
while, then expire or get the account flagged. This setup needs neither an account nor
anything pasted by hand; [compose.yml](compose.yml) adds three services next to `app`:

- `warp`: [Cloudflare WARP](https://one.one.one.one) as a SOCKS5 proxy, in userspace
  ([wgcf](https://github.com/ViRb3/wgcf) registers a free device,
  [wireproxy](https://github.com/windtf/wireproxy) runs the tunnel; no privileges). Only
  yt-dlp's traffic goes through it. The registration is made on first start and made
  again if the tunnel stays dead ([warp/entrypoint.sh](warp/entrypoint.sh)).
- `pot`: [bgutil-ytdlp-pot-provider](https://github.com/Brainicism/bgutil-ytdlp-pot-provider),
  which makes the "proof of origin" tokens YouTube wants from web clients (BotGuard, the
  mechanism Invidious uses).
- `plugin`: runs once, puts the yt-dlp plugin that asks `pot` for tokens in a volume
  mounted as `/etc/yt-dlp/plugins`.

[yt-dlp.conf](yt-dlp.conf) (mounted as `/etc/yt-dlp.conf`) ties them together. Both
parts are needed: tokens alone don't lift the block on the server's address, and WARP
alone gets no video formats.

## Setup

Copy this directory next to the `docker-compose.yml` that runs `app`, as `youtube/`:

    ln -s youtube/compose.yml docker-compose.override.yml
    docker compose up -d --build

## When downloads fail again

    docker compose ps                      # warp must be healthy
    docker compose logs --tail 20 warp
    docker compose exec app yt-dlp -v --simulate https://youtu.be/K643ZIiG-18

- yt-dlp updates itself when `app` starts: `docker compose restart app`.
- `pot` and its plugin: set `BGUTIL_VERSION` (in `.env`) to the
  [latest release](https://github.com/Brainicism/bgutil-ytdlp-pot-provider/releases),
  then `docker compose up -d`.
- A new WARP registration: `docker compose rm -sf warp && docker volume rm <project>_warp`,
  then `docker compose up -d`.
- The clients that work change over time (`player_client` in yt-dlp.conf): see yt-dlp's
  [PO token guide](https://github.com/yt-dlp/yt-dlp/wiki/PO-Token-Guide).
