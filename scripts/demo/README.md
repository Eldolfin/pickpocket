# Demo video

Records the demo shown in the main README (`docs/demo/demo.mp4` + `demo.webp`, and
`demo-light.*` for the light theme) with Playwright, so it can be regenerated whenever the
UI changes:

    cd scripts/demo
    npm install && npx playwright install chromium    # once
    npm run demo                                      # or: node record.mjs [--theme both|dark|light]

Needs `ffmpeg` (with libx264 and libwebp) and a Rust toolchain. It takes a couple of
minutes and doesn't download anything from YouTube:

- builds the current UI (`ui/`, into a temp dir: the embedded copy in the binary isn't
  touched) and `video-to-tab` (`cargo build --release`; set `VTT_BIN` to use an existing
  binary, `CARGO_TARGET_DIR` is honoured);
- starts `video-to-tab serve` on port 8790 (`--port`) with a temporary work directory
  seeded from [`sample/`](sample) (a processed song without its video);
- drives Chromium at 1440×900: pastes the link, follows the job, opens the sheet,
  edits the tab text (live preview), plays it on the synth (editor + fretboard), opens the
  teleprompter. The job itself is replayed (`jobEvents` in `record.mjs`, built from the
  sample's pages) since there's no video to process; everything else is the real app.
  The YouTube player is embedded as usual (network needed) but never played;
- captures every painted frame (DevTools screencast) and has ffmpeg encode them, with
  the waiting parts (job progress, rendering, page loads) sped up. It prints the
  timeline of the result (about 35 s).

The scenario is the `record()` function; the cursor, its easing, the typing pace and
the speed-ups are in the same file. `--keep` keeps the temp dir (frames, work dir).

`sample/K_PrJNNpZLY` is a song processed by the pipeline (strip images re-encoded with a
64-colour palette to keep the repo small). To use another one, copy a song directory
from a work dir without `video.mp4`, `contact_sheet.jpg`, `ocr_sheet.jpg`,
`ocr/digits.json` and `frames/*_frame.jpg`, and change `SONG` in `record.mjs`.
