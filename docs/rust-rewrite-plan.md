# Rust rewrite plan

Goal: same features and same results as the Python tool (≈1.2k lines), as a single
self-contained binary with fewer system dependencies, faster, and with a library core
that the UI can embed. The test data in `tests/cases/` is the contract: the rewrite
is done when the Rust implementation passes the same cases.

## What we keep, what we modernize

| concern | Python today | Rust | why |
|---|---|---|---|
| download | `yt-dlp` library (+ deno for YouTube's JS challenges) | spawn the **`yt-dlp` binary** (`--print-json`), auto-fetched into a cache dir if missing | YouTube breaks pure-Rust downloaders (`rusty_ytdl`) every few months; yt-dlp is fixed within days. Keep it a process boundary. |
| video decode | OpenCV `VideoCapture`, seeks | **ffmpeg as a subprocess** (`ffmpeg-sidecar` style): ffmpeg does `fps=4,crop=…` and streams raw RGB frames over a pipe; a second pass fetches the few frames each page needs | no libav linking/build pain, ffmpeg does the cropping and decimation natively (hardware decode for free), no slow random seeks |
| image processing | OpenCV + NumPy | **`image` + `imageproc`** (morphology, connected components), **`fast_image_resize`**, small hand-written kernels (HSV, median, projections) on `ndarray` or plain slices | pure Rust, no OpenCV build, everything we use is simple |
| OCR | Tesseract via `tesserocr` (C library + language data) | trait `Ocr` with two backends: **`ocrs`** (pure Rust, `rten` neural models, default) and **tesseract** (`leptess`/`tesseract-rs`, cargo feature) | removes the last system dependency; tesseract stays available to compare. Digits keep the current scheme: OCR only seeds labels, the nearest-neighbour vote over the whole video decides |
| PDF | `typst` CLI subprocess | **`typst` as a library** (`typst`, `typst-pdf`, `typst-kit` for fonts/packages), `fretwork` package vendored with `include_dir!` | no typst install, works offline, compiles in-process (lets the UI live-preview) |
| CLI | argparse | `clap` (derive) | |
| parallelism | thread pool for OCR | `rayon` over strips and glyphs | |
| errors / logs | prints | `thiserror` in the core, `anyhow` in binaries, `tracing` | |
| progress | prints | the core emits typed **events** (`PageFound`, `StripRead`, `Done`, …) through a channel | the UI and CLI subscribe to the same stream |

## Architecture

Cargo workspace:

```
crates/
  vtt-core/     library: the whole pipeline, no I/O policy (paths in, structs out)
    src/model.rs      Page, Strip, Bar, Event, Note, Section, Tab (serde)
    src/tabtext.rs    tab.txt parser + printer (round-trips)
    src/download.rs   yt-dlp process
    src/video.rs      ffmpeg process, frame iterator, strip detection
    src/pages.rs      page segmentation (band ink diff), median strips, labels
    src/geometry.rs   staff lines, barlines, repeats, stems, line erasing
    src/glyphs.rs     candidates, splitting (tall/wide blobs), features, kNN
    src/ocr/          trait Ocr + ocrs.rs + tesseract.rs (feature)
    src/bars.rs       bar building, numbering checks, merging
    src/typst.rs      tab -> Typst source, song meta, in-process compile
    src/events.rs     progress events
  vtt-cli/      `video-to-tab <url>` (same flags/outputs as today)
  vtt-app/      the UI (see the UI step; Tauri shell around the same web front-end)
tests/cases/    unchanged, shared with the Python version during the transition
```

Every stage is a pure function over data structs, as in Python today:
`download → extract_pages → read_strips → merge_bars → format_tab → to_typst → compile`.
Intermediate artefacts (`pages.json`, strips, `tab.txt`, overlay sheets) keep
their names and formats so both implementations can be diffed.

## Milestones

Each milestone ends with the matching test passing on **all** cases (a Rust
integration test that walks `tests/cases/*`, using `libtest-mimic` so each case is
its own test, same as the pytest parametrization).

1. **Scaffold** (½ day): workspace, CI (fmt, clippy, tests on macOS + Linux),
   case loader, `model.rs`, `tabtext.rs` with round-trip tests on every `tab.txt`.
2. **Typst** (1 day): `to_typst` + song meta + in-process compile with vendored
   fretwork. Gate: `song.typ` identical for all cases, PDFs compile.
3. **Strip OCR** (4–6 days, the bulk): geometry, glyphs, classification, bars,
   merging. Port function by function next to the Python source; add unit tests on
   single strips (e.g. "page 3 of K643 has barlines at …") generated from the
   Python implementation. Gate: `tab.txt` identical (notes) for all cases.
   - first with the tesseract backend (same engine → same seeds), then switch the
     default to `ocrs` and compare; keep tesseract only if `ocrs` loses accuracy.
4. **Pages** (2 days): ffmpeg frame stream, strip detection, segmentation, median
   strips, labels. Gate: `case.json` pages (times ± tolerance, labels).
5. **CLI + download** (1 day): end-to-end on the 6 videos, compare outputs with
   the Python tool on a few more videos from the channel.
6. **Performance & packaging** (1 day): profile (target: < 10 s for a 4-minute
   video, excluding download), `cargo-dist` release binaries (macOS arm/x86, Linux,
   Windows), first-run download of yt-dlp/ffmpeg if missing.
7. **Switch over**: delete the Python package, keep `tests/cases` as is.

≈ 2–3 weeks of focused work.

## Parity risks and how to handle them

- **Resampling/rounding differences** (OpenCV `INTER_AREA`/`INTER_CUBIC`, Otsu,
  median): thresholds were tuned on OpenCV output. Port these primitives exactly
  (they are short) instead of using the nearest library equivalent, and unit-test
  them against values dumped from Python.
- **OCR engine change**: the kNN vote makes digit reading robust to the seed
  engine, but bar numbers, chord names and labels are read directly. Measure per
  field on the cases; the tesseract feature is the fallback.
- **Snapshot cases** (all but K643 are unverified snapshots): a Rust result that
  differs may be *better*. Review those diffs visually with the overlay sheets
  before updating the expected files, and verify more of them by hand over time.
- **yt-dlp / YouTube changes**: unchanged risk, isolated behind the process boundary.

## Not in scope (same as today, candidates for later)

Rhythm from the beams, continuously scrolling tab (Kenneth Acoustic style),
standard notation, lyrics.
