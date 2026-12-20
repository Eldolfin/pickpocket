# video-to-tab

YouTube guitar tutorial with an on-screen tab → printable tab (Typst + PDF, using the
[`fretwork`](https://typst.app/universe/package/fretwork) package).

## Web UI

    uv run video-to-tab serve          # opens http://localhost:8737

Paste a link and watch it work (tab pages appear as they're found), then: the
engraved sheet, an editor for the tab text with live preview, and the detected pages
next to the YouTube player to compare. Songs are kept in `work/`.

Front-end: Svelte 5 + Vite + Tailwind 4 in `ui/`, built into
`src/video_to_tab/web/` (committed, so Node is only needed to change the UI:
`cd ui && npm install && npm run dev` with the server running, `npm run build` to update).
Back-end: FastAPI (`server.py`), progress over server-sent events.

## Command line

    uv run video-to-tab https://www.youtube.com/watch?v=K643ZIiG-18

Output in `work/<video id>/`: `song.pdf` and `song.typ`, plus `tab.txt` (the tab
as text), `contact_sheet.jpg` (detected pages) and `ocr_sheet.jpg` (what was read,
drawn under each original strip) for checking.

Requires `ffmpeg`, `tesseract` (for its language data), `typst` and `deno` (used by
yt-dlp for YouTube) on the PATH.

## Pipeline

1. `download.py`: yt-dlp, video only, ≤1080p.
2. `frames.py`: find the tab strip, split the video into distinct tab pages
   (per-band ink comparison of consecutive frames, ignoring the moving playhead and
   highlight), one median strip image per page, OCR of the section label.
3. `ocr.py`: per strip: staff lines, barlines, repeat signs, glyph candidates, bar
   numbers, chord names; digits of the whole video classified together (tesseract
   seeds + nearest-neighbour vote); bars merged across pages by number, with
   playing-order checks. Writes `tab.txt`.
4. `typst.py`: `tab.txt` → Typst (sections, repeats, ties, chords; eighth notes) → PDF.

## Known limitations

- Rhythm is not read: every note is an eighth note.
- Tab that scrolls continuously (e.g. Kenneth Acoustic) is not supported (warning).
- A few notes right after slide marks can be missed or misread.
- Chord names are occasionally misread (`Em` → `E`).

## Tests

    uv run pytest      # ~40 s, offline, data in tests/cases (see its README)

## Rust version

A Rust rewrite with the same usage and outputs lives next to the Python package
(Cargo workspace at the repo root: `crates/vtt-core` = the pipeline as a library,
`crates/vtt-cli` = the `video-to-tab` binary). Status, parity results and timings:
[`docs/rust-status.md`](docs/rust-status.md); plan:
[`docs/rust-rewrite-plan.md`](docs/rust-rewrite-plan.md).

    cargo build --release
    ./target/release/video-to-tab https://www.youtube.com/watch?v=K643ZIiG-18   # -o work
    cargo test --release        # parity gate on tests/cases (+ OpenCV-port and geometry tests)

Requirements: a Rust toolchain (1.92+), `ffmpeg`/`ffprobe` on the PATH, libtesseract
with its English data (found with pkg-config at build time: `brew install tesseract
pkg-config` / `apt install libtesseract-dev tesseract-ocr pkg-config`). Typst is
compiled in-process with a vendored `fretwork` (no typst install, works offline).
`yt-dlp` is taken from `$VTT_YTDLP` or the PATH, or downloaded on first use into
`~/.cache/video-to-tab/` (YouTube also needs `deno` for yt-dlp). About 2.5× faster
than the Python tool on full videos.

Options: `--ocr ocrs` (pure-Rust OCR, build with `--features vtt-core/ocrs`;
experimental, much less accurate), `RUST_LOG=info` for stage timings. Cargo features
of `vtt-core`: `tesseract` and `embedded-typst` (default; without the latter the
`typst` CLI is used). `video-to-tab serve` delegates to the Python web UI.

Developer helpers: `cargo run --release -p vtt-core --example read_strips --
tests/cases/<id>` (OCR a case's strips), `--example time_cases` (per-stage timings;
Python: `uv run python scripts/time_cases.py`), `scripts/dump_*.py` +
`--example dump_*` (diff intermediates of both implementations).
