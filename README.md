# <img src="ui/public/logo.svg" width="40" align="top" alt=""> Pickpocket

Lifts the tab out of a guitar video. Turns a YouTube guitar tutorial that shows tab on
screen into a printable tab (PDF, engraved with Typst and
[`fretwork`](https://typst.app/universe/package/fretwork)), and gives you a web UI to fix
it and practise with it. Runs locally.

(The binary, crates and repository are still called `video-to-tab`.)

<a href="docs/demo/demo.mp4"><picture>
  <source media="(prefers-color-scheme: light)" srcset="docs/demo/demo-light.webp">
  <img src="docs/demo/demo.webp" alt="Paste a YouTube link, watch the tab pages being found, then the engraved sheet, the editor with live preview, synth playback with the fretboard, and the teleprompter" width="100%">
</picture></a>

([MP4](docs/demo/demo.mp4), [light theme](docs/demo/demo-light.mp4); recorded by
[`scripts/demo`](scripts/demo/README.md), one command to redo it when the UI changes.)

## What it does

- **Link → tab.** Finds the tab strip in the video, splits it into pages, reads the
  digits, chords, bar numbers, sections and repeats, and writes `tab.txt`, `song.typ`
  and `song.pdf`. Several links or a playlist can be queued.
- **Live progress.** Pages show up as they are found, with a time estimate per stage
  and a hint when something fails (no tab in the video, outdated yt-dlp, missing
  ffmpeg...).
- **Editor.** The tab as text with a live preview of the sheet. Notes the OCR wasn't
  sure about are underlined; review mode (<kbd>⌥N</kbd>) steps through them with the
  strip crop they were read from. Corrections are learnt and help on later runs.
  Every version is kept (History tab, with diffs and restore).
- **Check against the video.** Detected pages next to the YouTube player. Bars and
  notes are synced with the video: click a bar to play from there, the bar and note
  being played are highlighted.
- **Practice.** Loop bars (<kbd>L</kbd>) at 0.5× or 0.75× (<kbd>-</kbd>/<kbd>+</kbd>),
  jump between sections (<kbd>←</kbd>/<kbd>→</kbd>, works with Bluetooth page
  turners), play the tab on a synth (<kbd>⇧Space</kbd>, or the bar under the cursor
  with <kbd>⌘↵</kbd>), a fretboard showing where the notes are (tuning and capo
  included).
- **Teleprompter** (<kbd>T</kbd>). The tab fullscreen in large type for a music stand,
  following the video or the synth note by note.
- **Slides, hammer-ons and pull-offs**, read from the slashes and arcs of the video
  (`sl.` labels help), in the tab text, the sheet, the synth and the fretboard. Dead
  notes (`x`) are read from the video, drawn on the sheet and played as a muted click.
- **Library.** Search, sort, favorites and tags; export/import songs as a zip.
- Keyboard shortcuts everywhere (<kbd>?</kbd> lists them), a command palette
  (<kbd>⌘K</kbd>), light and dark themes, a System page that checks dependencies.
- **CLI** for the same pipeline, and a Docker image.

Everything runs on your machine: the only network access is YouTube. Typst is
compiled in, no install needed.

## Quick start

With Docker (ffmpeg, tesseract, yt-dlp included, see [`docs/docker.md`](docs/docker.md)):

    docker run -p 8737:8737 -v ./work:/work ghcr.io/eldolfin/video-to-tab

From source, you need Rust 1.92+, `ffmpeg`/`ffprobe` and tesseract with its English
data (`brew install ffmpeg tesseract pkg-config`, or `apt install ffmpeg
libtesseract-dev tesseract-ocr pkg-config`):

    cargo build --release
    target/release/video-to-tab serve     # opens http://localhost:8737

`yt-dlp` is taken from `$VTT_YTDLP` or the PATH, or downloaded on first use into
`~/.cache/video-to-tab/`. YouTube also needs `deno` for yt-dlp. The System page tells
you what's missing.

`serve` options: `-o <work dir>` (default `work`), `--host`, `--port`, `--no-browser`.
When the processing code changes (a hash of it, recorded in each song's `meta.json`),
`serve` processes library songs again, one at a time after your own jobs, reusing their
video; a tab you edited stays current and the new reading goes into its history. Turn
this off in the queue, or for good with `VTT_AUTO_UPDATE=0`.
To keep an instance running that follows `master` (Docker Swarm, blue/green updates),
see [`deploy/local`](deploy/local/README.md).

## Command line

    video-to-tab https://www.youtube.com/watch?v=K643ZIiG-18     # -o work

Output in `work/<video id>/`:

| file | |
| --- | --- |
| `song.pdf`, `song.typ` | the sheet and its Typst source |
| `tab.txt` | the tab as text (format below) |
| `meta.json` | title, artist, tempo, time signature, tuning, capo, tags |
| `confidence.json` | OCR confidence of each note, where it was read, which were checked |
| `timings.json` | when each bar and note is played in the video, timed on the audio |
| `onsets.json` | note attacks heard in the audio (the rhythm the timings follow) |
| `video_timings.json` | when the video's image shows each bar (coarse anchors, the fallback without audio) |
| `contact_sheet.jpg`, `ocr_sheet.jpg` | detected pages, and what was read under each strip |
| `history/` | every version of `tab.txt` |

`video-to-tab retime work/<video id>...` times the bars of existing songs again
(after a timing improvement or a `tab.txt` edit) from their files: no download, no
OCR. The web UI does it by itself when a song's timings are from an older version.

Options: `RUST_LOG=info` for stage timings, `--log-format json` (or
`VTT_LOG_FORMAT=json`, also for `serve`) for JSON logs, `--ocr ocrs` for a pure-Rust
OCR (build with `--features vtt-pipeline/ocrs`; experimental, much less accurate). Cargo
features of `vtt-pipeline`: `tesseract` and `embedded-typst` (both default; without the
latter the `typst` CLI is used).

### `tab.txt`

    == Intro
    bar   1: |: @G 5/4 7/3 (3/6 0/2) 8/1
    bar   2: (7)/3 0/3s 2/3 :|x2

One line per bar, a blank line between video pages (one tab line each). `fret/string`
(string 1 = high e), `(f/s f/s)` for notes played together, `(f)/s` tied, `x/s` a dead
(muted) note, `@Chord` where a chord starts, `|:` and `:|xN` for repeats, and a suffix
for slide (`s`, `S` shift slide), hammer-on (`h`) or pull-off (`p`) to the next note on
that string.

## Known limitations

- Rhythm is not read: every note is an eighth note.
- Tab that scrolls continuously (e.g. Kenneth Acoustic) is not supported.
- A few notes touching slide or arc marks can be missed or misread; chord names are
  sometimes misread (`Em` → `E`). A slide whose slash isn't found reads as a
  hammer-on or pull-off when an arc joins the notes, or not at all.
- OCR results depend slightly on the tesseract version (expected outputs were checked
  with 5.5.4 and 5.5.5; see `known_difference` in `crates/vtt-pipeline/tests/cases.rs`).

## Development

Cargo workspace, one crate per feature so that a change only rebuilds what depends on
it (and parallel work touches different crates). Bottom to top:

| crate | what | uses |
|---|---|---|
| `vtt-model` | data model, the `tab.txt` format | |
| `vtt-cv` | image container, OpenCV ports, ink masks, staff geometry, drawing | |
| `vtt-download` | yt-dlp | |
| `vtt-history` | versions of `tab.txt` | |
| `vtt-typst` | tab text -> Typst -> PDF/SVG | |
| `vtt-ocr` | tesseract / ocrs behind one trait | cv |
| `vtt-events` | progress events, `meta.json`, job log, error hints, ETAs | model, download |
| `vtt-pages` | video frames -> tab pages | model, cv, ocr |
| `vtt-glyphs` | glyph candidates, features, kNN digit vote | model, cv, ocr |
| `vtt-strip` | one strip: geometry, glyphs, bar numbers, chords; techniques | glyphs, ... |
| `vtt-bars` | strips -> merged bars -> tab | strip, glyphs, ... |
| `vtt-timing` | when each bar and note is played (+ audio onsets) | bars, strip, model |
| `vtt-learn` | digit samples from manual corrections | bars, events, model |
| `vtt-pipeline` | the whole run, dependency checks | all of the above |
| `vtt-server` | web UI back-end (axum, server-sent events) | pipeline, ... |
| `vtt-cli` | the `video-to-tab` binary | pipeline, server |

How the pipeline works: [`docs/pipeline.md`](docs/pipeline.md).

    cargo test --release      # ~25 s, offline, data in tests/cases (see its README)

The UI is Svelte 5 + Vite + Tailwind 4 in `ui/`, built into `crates/vtt-server/web/`,
which is committed and embedded in the binary, so Node is only needed to change it:
`cd ui && npm install && npm run dev` with `video-to-tab serve` running, `npm run
build` to update the embedded copy.

Helpers (`cargo run --release --example <name>`, in `crates/*/examples`): `make_case <id>` (turn
`work/<id>/` into a test case), `read_strips tests/cases/<id>`, `time_cases`
(per-stage timings), `dump_strips` / `dump_glyphs` (intermediates as JSON, to diff
before/after a change).
