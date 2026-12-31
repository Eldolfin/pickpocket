#!/bin/sh
# Rebuilds scripts/demo/sample/song: draws the synthetic tutorial video, runs the
# pipeline on it (offline) and keeps the outputs (not the video). Also checks that
# the tab read is the tab drawn.
set -eu
cd "$(dirname "$0")/../.."
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
id=synthdemo01
work="$tmp/$id"
mkdir "$work"

cargo run --release -p vtt-pipeline --example synth_cases -- tutorial "$work/video.mp4"
duration=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "$work/video.mp4")
# a video already "downloaded": the pipeline doesn't call yt-dlp
cat > "$work/info.json" <<JSON
{
  "id": "$id",
  "title": "The Winner Takes It All - ABBA - Synthetic demo tab",
  "uploader": "Pickpocket",
  "channel": "Pickpocket",
  "channel_url": "https://github.com",
  "avatar": "",
  "duration": $duration,
  "width": 1920,
  "height": 1080,
  "file": "video.mp4",
  "youtube": { "fetched": $(date +%s) }
}
JSON
cargo run --release -p vtt-cli -- "$id" -o "$tmp"

# every bar drawn must be read back
grep '^bar' tests/cases/page-flips/tab.txt > "$tmp/drawn"
grep '^bar' "$work/tab.txt" > "$tmp/read"
diff "$tmp/drawn" "$tmp/read"
echo "tab read as drawn"

out=scripts/demo/sample/song
rm -rf scripts/demo/sample
mkdir -p "$out/frames" "$out/ocr" "$out/history"
for f in info.json meta.json pages.json tab.txt confidence.json timings.json \
  video_timings.json onsets.json song.typ song.pdf; do
  cp "$work/$f" "$out/"
done
cp -R "$work/preview" "$out/"
cp "$work"/history/* "$out/history/"
cp "$work"/ocr/bars.json "$work"/ocr/page_*.png "$out/ocr/"
cp "$work"/frames/page_*_strip.png "$out/frames/"
# no paths of this machine
sed -i.bak "s|$tmp|/work|g" "$out/pages.json" && rm "$out/pages.json.bak"
du -sh "$out"
