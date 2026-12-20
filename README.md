# video-to-tab

YouTube guitar tutorial with an on-screen tab → printable tab (Typst + PDF, using the
[`fretwork`](https://typst.app/universe/package/fretwork) package).

## Demo

<a href="docs/demo/demo.mp4"><picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/demo/demo-light.webp">
  <img src="docs/demo/demo.webp" alt="Paste a YouTube link, watch the tab pages being found, then the engraved sheet, the editor with live preview, synth playback with the fretboard, and the teleprompter" width="100%">
</picture></a>

Paste a link → tab pages found → sheet → editor with live preview → playback with the
fretboard → teleprompter ([MP4](docs/demo/demo.mp4), [light](docs/demo/demo-light.mp4)).
Regenerated with one command, see [`scripts/demo`](scripts/demo/README.md).

## Build

    cargo build --release      # binary: target/release/video-to-tab

Requirements: a Rust toolchain (1.92+), `ffmpeg`/`ffprobe` on the PATH, libtesseract
with its English data (found with pkg-config at build time: `brew install tesseract
pkg-config` / `apt install libtesseract-dev tesseract-ocr pkg-config`). Typst is
compiled in-process with a vendored `fretwork` (no typst install, works offline).
`yt-dlp` is taken from `$VTT_YTDLP` or the PATH, or downloaded on first use into
`~/.cache/video-to-tab/` (YouTube also needs `deno` for yt-dlp).

## Web UI

    video-to-tab serve          # opens http://localhost:8737   (-o work, --host, --port, --no-browser)

Or with Docker (ffmpeg, tesseract, yt-dlp and deno included, see
[`docs/docker.md`](docs/docker.md)):

    docker run -p 8737:8737 -v ./work:/work ghcr.io/eldolfin/video-to-tab

Paste a link and watch it work (tab pages appear as they're found), then: the
engraved sheet, an editor for the tab text with live preview, and the detected pages
next to the YouTube player to compare. Video and bars are synced: click a bar (in the
bar list beside the sheet, or a `bar N:` label in the editor) to play the video from
there, and the bar being played is highlighted (in the editor, the note too: each note
is timed, see `timings.json` below). A fretboard under the video shows
where the notes being played are on the neck (tuning and capo included), following the
video or the tab synth. The title form also edits the sheet
header: tempo, time signature, tuning and capo (`meta.json`). Notes the OCR was unsure
about are underlined in the editor; *N to check* (or <kbd>⌥N</kbd>) opens the review
mode, which steps through them least sure first, showing each one boxed on its strip
crop next to the value read: accept it (saved as `checked` in `confidence.json`) or type
a fix. *Teleprompter* (<kbd>T</kbd>) opens the tab fullscreen in large
type (A−/A+) for a music stand: it follows the video (by its bar and note timings) or the
synth playback, highlighting the bar and the note being played and keeping them in the
upper third of the screen (gliding to the next line as its last bar is played) so the
next lines are always visible; click a note to play from there,
<kbd>Space</kbd> plays/pauses, <kbd>↑</kbd>/<kbd>↓</kbd> or the wheel scroll by hand,
<kbd>Esc</kbd> closes. Songs are kept in `work/`.
The library can be searched (title, artist, uploader, tags) and sorted by date added,
title or artist; favorites and tags (e.g. `learning`, `mastered`) are saved in each
song's `meta.json` and kept when a song is re-run. The *System* page
(`GET /api/health`) shows which dependencies are found, their versions, and how to
install what's missing, and the recent jobs (per-stage durations, pages and bars found,
warnings, error; the last 50 runs are kept in `work/jobs.jsonl`).
Several links (one per line) or a playlist link can be queued at once: videos are
processed one after another, the running one is followed and the queue shows each
job's status (queued jobs can be cancelled).

Each stage shows an estimate of its remaining time (guessed from the video's duration,
then measured), and common failures (no tab in the video, YouTube blocking or an
outdated yt-dlp, missing ffmpeg/tesseract) come with a hint on what to do
(`crates/vtt-core/src/errors.rs`).

Every version of the tab text is kept in `work/<id>/history/` (the OCR output, saved
edits, restores, and the current tab before a re-run overwrites it): the History tab
lists them with a diff against the current tab or the previous version, and restores
one.

The OCR learns from manual corrections: when a note is fixed in the editor (or in
`tab.txt` on disk before a re-run), its glyphs and the corrected digits are kept as
labelled samples in `work/glyph-samples.json`, which join the digit vote on later
runs (re-runs and other videos in the same font). See `crates/vtt-core/src/learn.rs`.

Backup: *Export* on a song or *Export all* on the home page downloads a zip of the
song folders (`<id>/...`, without the video, which can be downloaded again); *Import*
adds the songs of such a zip to the library (asking before replacing existing ones),
e.g. to move them to another machine or work directory.

Front-end: Svelte 5 + Vite + Tailwind 4 in `ui/`, built into
`crates/vtt-server/web/` (committed and embedded in the binary, so Node is only
needed to change the UI: `cd ui && npm install && npm run dev` with `video-to-tab
serve` running, `npm run build` to update). Back-end: axum (`crates/vtt-server`),
progress over server-sent events.

## Command line

    video-to-tab https://www.youtube.com/watch?v=K643ZIiG-18     # -o work

Output in `work/<video id>/`: `song.pdf` and `song.typ`, plus `tab.txt` (the tab
as text), `confidence.json` (per-note OCR confidence), `timings.json` (when each bar
and each of its notes is played: page start/end + the playhead position tracked during
page detection, notes placed by their position on the strip, then snapped to the
attacks heard in the audio), `onsets.json` (those attacks),
`contact_sheet.jpg` (detected pages) and `ocr_sheet.jpg` (what was read, drawn under
each original strip, uncertain notes underlined in orange) for checking.

Options: `--ocr ocrs` (pure-Rust OCR, build with `--features vtt-core/ocrs`;
experimental, much less accurate), `RUST_LOG=info` for stage timings,
`--log-format json` (or `VTT_LOG_FORMAT=json`, also for `serve`) for one JSON object
per log line, e.g. for container log collectors (level `info` by default then, with a
`job finished` summary per run). Cargo features
of `vtt-core`: `tesseract` and `embedded-typst` (default; without the latter the
`typst` CLI is used).

## Pipeline

Cargo workspace: `crates/vtt-core` (the pipeline as a library), `crates/vtt-server`
(web UI back-end), `crates/vtt-cli` (the `video-to-tab` binary).

1. `download.rs`: yt-dlp, video only, ≤1080p; `info.json` cached so re-runs don't
   touch the network. The audio track is fetched on its own (smallest format), only to
   find note onsets (`onsets.rs`: spectral flux peaks, kept in `onsets.json`), then
   deleted. Also records the channel (name, URL, avatar from a metadata-only
   yt-dlp call on the channel page), shown in the library.
2. `pages.rs` (+ `video.rs`: ffmpeg): find the tab strip, split the video into
   distinct tab pages in one decoding pass (per-band ink comparison of consecutive
   frames, ignoring the moving playhead and highlight), one median strip image per
   page, OCR of the section label.
3. `strip.rs`, `geometry.rs`, `glyphs.rs`, `bars.rs`: per strip: staff lines,
   barlines, repeat signs, glyph candidates, bar numbers, chord names; digits of the
   whole video classified together (tesseract seeds + nearest-neighbour vote); bars
   merged across pages by number, with playing-order checks. Writes `tab.txt`, and
   `confidence.json`: each note's confidence (share of the kNN vote, lowered when
   tesseract's own reads disagree), the page it was read on and its box on the strip;
   the editor underlines notes below 0.7 and its review mode shows them one by one.
4. `typst.rs`: `tab.txt` → Typst (sections as boxed rehearsal marks, repeats, ties,
   chords; eighth notes; tempo, time signature, tuning and capo in the header) → PDF
   and SVG previews.

`cv.rs` holds ports of the few OpenCV primitives used, following OpenCV's arithmetic
(the thresholds were tuned on OpenCV output). History of the rewrite from Python:
[`docs/rust-status.md`](docs/rust-status.md), [`docs/rust-rewrite-plan.md`](docs/rust-rewrite-plan.md).

## Known limitations

- Rhythm is not read: every note is an eighth note.
- Tab that scrolls continuously (e.g. Kenneth Acoustic) is not supported (warning).
- A few notes right after slide marks can be missed or misread.
- Chord names are occasionally misread (`Em` → `E`).
- OCR results depend slightly on the tesseract version. The test cases' expected
  outputs were checked with 5.5.4 and 5.5.5; with other versions (e.g. Ubuntu's
  5.5.0 in CI) the OCR-dependent checks print their diff but don't fail (see
  `known_difference` in `crates/vtt-core/tests/cases.rs`).

## Tests

    cargo test --release      # ~25 s, offline, data in tests/cases (see its README)

Developer helpers (`cargo run --release -p vtt-core --example <name>`): `make_case
<id>` (turn `work/<id>/` into a test case), `read_strips tests/cases/<id>` (OCR a
case's strips), `time_cases` (per-stage timings), `dump_strips` / `dump_glyphs`
(intermediates as JSON, to diff before/after a change).
