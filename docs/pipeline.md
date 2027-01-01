# Pipeline

One crate per stage (see the table in the README): `vtt-download`, `vtt-pages`,
`vtt-glyphs` + `vtt-strip` + `vtt-bars`, `vtt-timing`, `vtt-typst`, run by
`vtt-pipeline`; `vtt-server` is the web UI back-end, `vtt-cli` the `pickpocket`
binary. File names below are under `crates/vtt-*/src/` (a crate's main file is its
`lib.rs`).

1. `download.rs`: yt-dlp, video only, ≤1080p; `info.json` cached so re-runs don't
   touch the network. The audio track is fetched on its own (smallest format), only to
   find note onsets and the pitches that come in with each (`onsets.rs`, kept in
   `onsets.json`), then deleted. The notes are timed by matching the tab's pitches to
   those, in order (`align.rs`); when the audio doesn't follow the tab, from the
   page times. Also records the channel (name, URL, avatar from a metadata-only
   yt-dlp call on the channel page), shown in the library.
2. `pages.rs` (+ `video.rs`: ffmpeg): find the tab strip, split the video into
   distinct tab pages in one decoding pass (per-band ink comparison of consecutive
   frames, ignoring the moving playhead and highlight), one median strip image per
   page, OCR of the section label.
3. `strip.rs`, `geometry.rs`, `glyphs.rs`, `bars.rs`: per strip: staff lines,
   barlines, repeat signs, glyph candidates (slide slashes, arc ends and strum arrows
   glued to digits are cut off), bar numbers, chord names; digits of the whole video
   classified together (tesseract seeds + nearest-neighbour vote); `techniques.rs`:
   slides (a slash between two notes of a string), hammer-ons and pull-offs (an arc
   over them, an `sl.` label above it makes it a slide); bars
   merged across pages by number, with playing-order checks. Writes `tab.txt`, and
   `confidence.json`: each note's confidence (share of the kNN vote, lowered when
   tesseract's own reads disagree), the page it was read on and its box on the strip;
   the editor underlines notes below 0.7 and its review mode shows them one by one.
4. `typst.rs`: `tab.txt` → Typst (sections as boxed rehearsal marks, repeats, ties,
   chords; eighth notes; tempo, time signature, tuning and capo in the header) → PDF
   and SVG previews.

`cv.rs` holds ports of the few OpenCV primitives used, following OpenCV's arithmetic
(the thresholds were tuned on OpenCV output).

## Crates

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
| `vtt-cli` | the `pickpocket` binary | pipeline, server |
