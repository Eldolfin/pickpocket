# Usage

## Server

`serve` options: `-o <work dir>` (default `work`), `--host`, `--port`, `--no-browser`.
When the processing code changes (a hash of it, recorded in each song's `meta.json`),
`serve` processes library songs again, one at a time after your own jobs, reusing their
video; a tab you edited stays current and the new reading goes into its history. Turn
this off in the queue, or for good with `VTT_AUTO_UPDATE=0`.
To keep an instance running that follows `main` (Docker Swarm, blue/green updates),
see [`deploy/local`](../deploy/local/README.md).

## Command line

    pickpocket <youtube url>     # -o work

Output in `work/<video id>/`:

| file | |
| --- | --- |
| `song.pdf`, `song.typ` | the sheet and its Typst source |
| `tab.txt` | the tab as text (format below) |
| `meta.json` | title, artist, tempo, time signature, tuning, capo, tags |
| `info.json`, `comments.json` | the video's YouTube data and top comments |
| `confidence.json` | OCR confidence of each note, where it was read, which were checked |
| `timings.json` | when each bar and note is played in the video, timed on the audio |
| `onsets.json` | note attacks heard in the audio (the rhythm the timings follow) |
| `video_timings.json` | when the video's image shows each bar (coarse anchors, the fallback without audio) |
| `contact_sheet.jpg`, `ocr_sheet.jpg` | detected pages, and what was read under each strip |
| `history/` | every version of `tab.txt` |

`pickpocket retime work/<video id>...` times the bars of existing songs again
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

