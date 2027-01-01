#!/bin/sh
# Put the yt-dlp plugin of bgutil-ytdlp-pot-provider $BGUTIL_VERSION (the version of the
# `pot` server) in /plugins, a volume the app mounts as /etc/yt-dlp/plugins. Does
# nothing when it's already there, so a restart doesn't need GitHub.
set -eu
version=${BGUTIL_VERSION:?set BGUTIL_VERSION}
zip=/plugins/bgutil-ytdlp-pot-provider-$version.zip
if [ ! -s "$zip" ]; then
    curl -fsSL --retry 5 --retry-delay 3 -o "$zip.part" \
        "https://github.com/Brainicism/bgutil-ytdlp-pot-provider/releases/download/$version/bgutil-ytdlp-pot-provider.zip"
    mv "$zip.part" "$zip"
    echo "fetched $zip"
fi
# one version at a time: yt-dlp loads every zip in the directory
find /plugins -maxdepth 1 -type f ! -name "$(basename "$zip")" -delete
chmod 644 "$zip"
