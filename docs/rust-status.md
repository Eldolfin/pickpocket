# Rust rewrite: status

Implementation of [`rust-rewrite-plan.md`](rust-rewrite-plan.md), milestones 1–7.
The Python package has been removed (milestone 7, "switch over"); the comparisons
with it below were made before that, and its code is in the git history.

## Summary

| | |
|---|---|
| Workspace | `Cargo.toml`, `crates/vtt-*` (one library crate per pipeline stage, `vtt-pipeline` runs them all), `crates/vtt-server` (web UI back-end, axum), `crates/vtt-cli` (binary `video-to-tab`) |
| Web UI | `video-to-tab serve [-o work] [--port 8737] [--no-browser]`: same JSON API + server-sent events as the former FastAPI server, Svelte front-end embedded in the binary; API tests in `crates/vtt-server/tests/api.rs` |
| CLI | `video-to-tab <url> [-o work]`, same outputs as the Python tool (`work/<id>/`: `song.pdf`, `song.typ`, `tab.txt`, `pages.json`, `contact_sheet.jpg`, `ocr_sheet.jpg`, `frames/`, `ocr/`, `preview/`, `meta.json`, `info.json`) |
| Parity gate | `cargo test` → `crates/vtt-pipeline/tests/cases.rs` (libtest-mimic, one test per case × check: `tabtext`, `typst`, `ocr_notes`, `ocr_chords`, `pages`) walking `tests/cases/*` |
| Result | 30/30 checks pass; 3 of them are marked *known difference* (tesseract version, see below). With the tesseract build the Python tool uses (5.5.4), all 30 pass strictly |
| Speed | 1.6–1.9× faster than Python on the offline test clips, 2.2–2.9× on full videos (≈ 8–13 s for 2–4 minute 1080p AV1 videos, excluding download) |

Other tests: `tests/cv.rs` (every ported OpenCV primitive against values dumped from
OpenCV), `tests/strips.rs` (strip geometry — staff lines, barlines, repeats, glyph
boxes/strings/kinds and their order — identical to Python on **every page of every
case**, OCR-independent), unit tests (tab text round trip, song metadata, ties, video
ids, Typst error reporting).

## Parity per test case

`cargo test` on this machine (macOS arm64, tesseract 5.5.5 from Homebrew):

| case | tabtext | typst | ocr_notes | ocr_chords | pages |
|---|---|---|---|---|---|
| `c5RGKOY4Uyw` | ✅ | ✅ | ✅ | ✅ | ✅ |
| `Cz_ZY6WCGKE` | ✅ | ✅ | ✅ | ✅ | ✅ |
| `D4JwjgR0MZk` | ✅ | ✅ | ✅ | ✅ | ⚠️ known difference |
| `DzH7sJITEMU` | ✅ | ✅ | ✅ | ✅ | ✅ |
| `K643ZIiG-18` | ✅ | ✅ | ✅ | ✅ (expected failure, as in Python: `known_chord_errors`) | ✅ |
| `TFFwfZXMnS0` | ✅ | ✅ | ⚠️ known difference | ⚠️ known difference | ✅ |

With libtesseract 5.5.4 (the build bundled in the `tesserocr` wheel; checked by
pointing `DYLD_LIBRARY_PATH` at it) every check passes strictly: the Rust port is
exact, the known differences come only from the OCR engine version.

### Known differences (tesseract 5.5.5 vs 5.5.4)

They are declared in `known_difference()` in `tests/cases.rs`: such checks still run
and print their diff, but don't fail; they are strict again when the linked
tesseract is 5.5.4.

- **`TFFwfZXMnS0` notes**: tesseract 5.5.5 reads ~13 % of the digit glyphs differently
  in its two modes, which changes the self-labelled templates; after the
  nearest-neighbour vote, 3 notes differ (bars 7, 62, 101). Checked visually: bar 62
  is *right* with 5.5.5 (the snapshot's `8/3` is a `5`), bars 7 and 101 lose a note
  glued to a slide mark.
- **`D4JwjgR0MZk` page 12 label**: 5.5.5 reads "Reff", which is what the video shows
  on that page (the snapshot has "Bridge").

Everything up to the OCR engine's input is bit-identical: the glyph crops, their
binarisation and the images handed to tesseract are byte-for-byte the same as in
Python (verified on single glyphs), and so are the strip geometry and features.

### End to end on full videos (download + all stages)

Compared with the Python tool on the same downloaded files (`work/<id>/`):

| video | pages.json | tab.txt |
|---|---|---|
| `K643ZIiG-18` The Winner Takes It All (test case) | identical | 1 chord differs: bar 45 `D/F#` (Rust, correct) vs `D/F` (Python, a known Python error) |
| `A_HYDoMi45g` In My Life | identical | 1 chord: bar 31 `@F#m` missed by Rust |
| `BjuubKfeiiI` Yesterday | 2 labels: Rust finds "Verse" on pages 1–2 (correct, visible in the frame), Python none | identical notes; one extra `== Verse` heading |
| `83Xt2ZFPGH0` My Heart Will Go On | identical | identical |

All differences are OCR-engine-version reads (same mechanism as above).

## Milestones

### 1. Scaffold — done
Workspace, CI workflow (`.github/workflows/rust.yml`: fmt, clippy `-D warnings`, tests
on macOS + Linux; not run here), case loader + libtest-mimic harness, `model.rs`
(OCR-side `Bar`/`Event`/`Note` with pixel positions, and the position-free `Tab`),
`tabtext.rs` (strict parser + printer; round-trips every `tab.txt`).

### 2. Typst — done
`typst.rs`: `to_typst` (sections, one tab line per page, `|:`/`:|xN`, ties → `~`, `@Chord`,
sticky eighths), `song_meta` (title/artist cleanup incl. emoji, generic words,
`(Artist)` titles, ALL-CAPS), `slug`. **`song.typ` identical on all 6 cases.**
Compilation is in-process with the `typst` 0.15 crates (feature `embedded-typst`, on
by default): a minimal `World` with the main file, a vendored copy of
`fretwork 0.2.0` (`crates/vtt-typst/vendor/`, EUPL-1.2, embedded with `include_dir!`)
and system + embedded fonts. No typst install or network needed; PDFs compile for all
cases and Typst errors are reported like the CLI's (`unexpected character`, used by the
web editor). Without the feature, the `typst` CLI is used.

### 3. Strip OCR — done
Ported function by function:
- `cv.rs`: the OpenCV primitives, following OpenCV's arithmetic — fixed-point
  BGR→gray, BGR→HSV (including OpenCV 5's slightly different vectorised saturation
  and the scalar tail of each row), `INTER_AREA` (generic tables, the 2×2 fast path,
  and the bilinear "area" coefficients used when enlarging float images),
  `INTER_CUBIC` (fixed-point coefficients; the vertical pass reproduces the NEON
  float path + scalar tail), Otsu, morphology with OpenCV's border rules (van
  Herk/Gil-Werman, O(1) per pixel), connected components with OpenCV's label order
  (first 2×2 block in raster order — it matters for ties when sorting glyphs),
  numpy-style medians. All checked against OpenCV output (`tests/data/cv.json`,
  generated by `scripts/dump_cv_vectors.py`).
- `ink.rs` (playhead / ink masks), `geometry.rs` (staff lines, barlines, repeats,
  line/stem erasing), `glyphs.rs` (candidates, unglueing, tall-blob cuts, features,
  seeds + kNN vote), `strip.rs` (per-strip analysis, bar numbers, chord names),
  `bars.rs` (notes/events, offset vote, merging with playing-order checks,
  `format_tab`).
- OCR: `ocr/` with a small `Ocr` trait; **tesseract through its C API** (own FFI
  declarations, linked with pkg-config; no bindgen/clang needed), a pool of engines
  per configuration, `classify_enable_learning=0` as in Python.
- Debug fixtures/scripts used to diff the implementations: `scripts/dump_strips.py`
  ↔ `examples/dump_strips.rs`, `scripts/dump_glyphs.py` ↔ `examples/dump_glyphs.rs`,
  `examples/glyph_crop.rs`, `examples/read_strips.rs`.

### 4. Pages — done
`video.rs` (ffmpeg/ffprobe subprocesses: frames selected by index while decoding,
cropped before the YUV→BGR conversion at even rows — verified bit-identical to
OpenCV's `VideoCapture` frames), `pages.rs` (strip/staff region detection, band ink
diff segmentation, median strips, label OCR with majority vote, contact sheet),
`draw.rs` (lines, rectangles, text with DejaVu Sans Mono from `typst-assets`, for
the contact/OCR sheets). Pages match on all cases (one label known difference, above).

### 5. CLI + download — done
`download.rs`: the `yt-dlp` program (`-j --no-simulate`, progress via
`--progress-template`), same format selection and output template as Python, cached
`info.json` (compatible with the Python tool's) so re-runs don't touch the network.
Lookup: `$VTT_YTDLP`, `yt-dlp` on PATH, cache dir, else the standalone release is
fetched into `~/.cache/video-to-tab/` with curl. `events.rs`: typed progress events
(serialised like the Python event dicts) and `SongMeta`. `pipeline.rs`: `run` /
`read_pages` (OCR overlays and `ocr_sheet.jpg`) / `build` (tab.txt, song.typ, PDF,
SVG previews) / `meta.json`. `vtt-cli`: same usage and console output as the Python
CLI, plus `--ocr`. End-to-end results: table above.

### 6. Performance & packaging — done (packaging partly)
Changes driven by measurements (`examples/bench.rs`, `examples/time_cases.rs` vs
`scripts/time_cases.py`, macOS `sample`):
- **One decoding pass** instead of Python's full decode + ~140 seeks: the sampled
  frames of pages still being decided are kept in memory LZ4-compressed; ink masks
  are computed in parallel batches; segmentation runs online in playing order and a
  worker thread finishes each page (median strip, label vote, files) as soon as it
  can no longer merge with the next one.
- Strip region from **keyframes only** (`-skip_frame nokey`): 0.7 s instead of 4–7 s
  of exact seeks on AV1 1080p.
- O(1) morphology: strip analysis 121 ms → 27 ms per strip.
- Tried and dropped: memoising OCR of identical images (no two glyph or label images
  turned out byte-identical).

Timings (this machine: 2 performance + 4 efficiency cores; Python = the current
tool with its own threading; both with tesseract):

Offline test cases, per stage (`scripts/time_cases.py` / `examples/time_cases.rs`):

| case | Python pages / ocr / typst | Rust pages / ocr / typst | total Python → Rust |
|---|---|---|---|
| `Cz_ZY6WCGKE` | 5.08 / 1.18 / 0.30 | 2.81 / 0.92 / 0.42 | 6.55 → 4.15 s |
| `D4JwjgR0MZk` | 4.94 / 1.36 / 0.21 | 2.96 / 0.76 / 0.15 | 6.51 → 3.87 s |
| `DzH7sJITEMU` | 6.41 / 1.53 / 0.36 | 3.63 / 0.80 / 0.23 | 8.30 → 4.65 s |
| `K643ZIiG-18` | 6.32 / 1.94 / 0.26 | 3.98 / 0.91 / 0.18 | 8.51 → 5.07 s |
| `TFFwfZXMnS0` | 6.52 / 2.21 / 0.32 | 3.99 / 1.14 / 0.31 | 9.04 → 5.44 s |
| `c5RGKOY4Uyw` | 3.81 / 1.33 / 0.29 | 2.10 / 0.82 / 0.23 | 5.43 → 3.15 s |

Full videos, whole CLI run with the video already downloaded (1080p AV1 from YouTube):

| video | length | Python | Rust |
|---|---|---|---|
| `K643ZIiG-18` | 224 s | 29.5 s | 11.8 s |
| `A_HYDoMi45g` | 183 s | 26.3 s | 12.1 s |
| `BjuubKfeiiI` | 132 s | 23.2 s | 8.1 s |
| `83Xt2ZFPGH0` | 220 s | 31.5 s | 12.6 s |

`cargo test --release` (all checks, 6 cases): ~25 s; `uv run pytest`: ~35–40 s.

The plan's "< 10 s for a 4-minute video" target is just missed: decoding the AV1
stream alone takes ~7 s of wall time (≈30 CPU-seconds in dav1d) on this machine and
the rest of the pipeline overlaps with it. Options if needed: prefer H.264 formats in
the yt-dlp format string (much cheaper to decode, but different pixels than the
Python tool gets), or hardware decoding where it is faster than dav1d.

Packaging: not done (`cargo-dist` was optional). The binary needs `ffmpeg`/`ffprobe`
on the PATH and libtesseract + `eng.traineddata` (yt-dlp is fetched automatically);
ffmpeg is not auto-fetched yet.

## Deviations from the plan, and why

- **Tesseract stays the default OCR; `ocrs` is an optional feature** (`--features
  vtt-pipeline/ocrs`, `--ocr ocrs`). The models download fine (fetched into the cache dir
  on first use), but on the cases ocrs is far less accurate for this job: on
  `K643ZIiG-18` 72 of 80 lines differ (zeros read as 8s, bar numbers and chord names
  off) and it is ~3× slower. Matching the tesseract-tuned seeding/thresholds would be
  a project of its own. The plan said to keep tesseract if ocrs loses accuracy.
- **Tesseract via a hand-written FFI to its C API** rather than `leptess` /
  `tesseract-rs`: no bindgen/libclang build dependency, exactly the calls tesserocr
  makes, and a pool of engines that can be shut down before libtesseract's static
  destructors run (no "LEAK" warnings at exit).
- **ffmpeg CLI with `select`/`crop` filters** instead of `ffmpeg-sidecar` (a trivial
  amount of code, no extra dependency). A flat `eq(n,a)+eq(n,b)+…` select expression
  overflows ffmpeg's parser beyond ~100 terms, so index sets are balanced trees.
- **Region detection samples keyframes** near the 30 positions instead of exact frames
  (much cheaper; the strip top is a median and is identical on all videos tried). With
  fewer than 15 keyframes it seeks to exact frames like the Python version.
- **`frames/page_NNN_frame.jpg` is the label area + strip**, not the full frame (that
  is all the single decoding pass keeps).
- **Light-on-dark tabs** (`Region::invert`): the Lab lightness inversion is a float
  implementation, not bit-exact with OpenCV's 8-bit Lab; no test case uses it.
- **Web UI server: axum** (`crates/vtt-server`) rather than Tauri: a drop-in for the
  FastAPI server (same routes and JSON, so the Svelte front-end is unchanged), with
  the built front-end embedded via `include_dir!`. Jobs run on a thread, one at a
  time; their events are kept and replayed to each SSE subscriber.

## Remaining work

- Package releases (cargo-dist), fetch ffmpeg on first run, optionally vendor/static-link
  libtesseract (or reach accuracy parity with a pure-Rust OCR) to drop the system
  dependencies.
- Review the snapshot cases against the known differences above and fix the expected
  files where the Rust reading is the correct one (bar 62 of `TFFwfZXMnS0`, page 12 of
  `D4JwjgR0MZk`).
- Possibly prefer H.264 downloads for speed (would change the input pixels).
