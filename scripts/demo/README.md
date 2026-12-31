# Demo video

Records a demo of the app (`docs/demo/demo.mp4`, 1920x1080 with sound, and the still
`demo.jpg`) with Playwright, so it can be regenerated whenever the UI changes:

    cd scripts/demo
    npm install && npx playwright install chromium    # once
    DEMO_VIDEO=<YouTube URL> npm run demo             # or: just demo <URL>

`DEMO_VIDEO` is the synthetic tutorial (see below) as uploaded to YouTube; without it
the player says the video is unavailable. Options: `node record.mjs --theme light`,
`DEMO_OUT=<dir>` to write elsewhere.

Needs `ffmpeg` (with libx264) and a Rust toolchain. It takes a couple of
minutes and doesn't download anything from YouTube:

- builds the current UI (`ui/`, into a temp dir: the embedded copy in the binary isn't
  touched) and `pickpocket` (`cargo build --release`; set `VTT_BIN` to use an existing
  binary, `CARGO_TARGET_DIR` is honoured);
- starts `pickpocket serve` on port 8790 (`--port`) with a temporary work directory
  seeded from [`sample/`](sample) (a processed song without its video);
- drives Chromium at 1440×810 scaled to 1920×1080: pastes the link, follows the job, opens the sheet,
  edits the tab text (live preview), picks a guitar sound, plays the tab on the synth
  (editor + fretboard), opens the teleprompter. The job itself is replayed (`jobEvents` in `record.mjs`, built from the
  sample's pages) since there's no video to process; everything else is the real app.
  The YouTube player is embedded as usual (network needed) but never played;
- captures every painted frame (DevTools screencast) and has ffmpeg encode them, with
  the waiting parts (job progress, rendering, page loads) sped up. The sound is what
  the synth sends to the speakers, recorded in the page (the video is never played). It
  prints the timeline of the result (about 50 s).

The scenario is the `record()` function; the cursor, its easing, the typing pace and
the speed-ups are in the same file. `--keep` keeps the temp dir (frames, work dir).

## The sample

`sample/song` is the synthetic tutorial video as processed by the pipeline. The video is
drawn and played by a program from `tests/cases/page-flips/tab.txt`
([`synth/tutorial.rs`](../../crates/vtt-pipeline/examples/synth/tutorial.rs)):

    just tutorial [out.mp4]      # the video, to upload (default work/tutorial.mp4)
    just demo-sample             # rebuild sample/ from it (scripts/demo/make-sample.sh)
