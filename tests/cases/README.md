# Test cases

Synthetic tutorial videos, drawn from a `tab.txt` by
[`synth_cases`](../../crates/vtt-pipeline/examples/synth_cases.rs) (the music is short
excerpts of existing songs). What is expected is what was drawn. Plain data, so it can be
reused if the implementation changes (e.g. a rewrite in another language).

| case | what it covers |
|---|---|
| `page-flips` | pages flip; section labels, chords, a repeat, a tied note |
| `scrolling` | the tab slides to the next window, which starts mid-system with the previous window's last bar |
| `notation` | standard notation above the tab, cream paper, a repeat |
| `techniques` | slides, hammer-ons, pull-offs, dead notes (`x`) |

| file | what |
|---|---|
| `tab.txt` | the source of the case, edited by hand; also the expected tab (output of OCR, input of the Typst step), see below |
| `case.json` | `title`/`uploader` (song header), `time_tolerance` (s), `pages`: expected `[start, end, label]` of each tab page |
| `video.mp4` | input of page detection: the tab strip and the label area above it, 4 fps, keyframe every 2 s, no audio |
| `strips/page_NNN.webp` | lossless image of each page as page detection cuts it from the video, input of the OCR step |
| `song.typ` | expected Typst source generated from `tab.txt` |
| `techniques.json` | optional: the slides, hammer-ons and pull-offs drawn, see below (all must be found, and no other) |

To change a case or add one, write its `tab.txt` (and add it to `CASES` in the
generator if new), then regenerate (`just synth-cases`, needs ffmpeg and tesseract):

    cargo run --release -p vtt-pipeline --example synth_cases [-- <name>...]

The generator also writes the song files of the timing tests
(`crates/vtt-pipeline/tests/data/timing/`). The geometry snapshots of `vtt-strip` are
made from the strips:

    cargo run --release -p vtt-bars --example dump_strips -- tests/cases/<name> > crates/vtt-strip/tests/data/strips/<name>.json

`tab.txt` format: `== Section` headings, then one line per bar `bar N: <events>`, a
blank line between video pages (each becomes one tab line). An event is `fret/string`
(string 1 = high e), `(f/s f/s ...)` for notes played together, `(f)/s` for a tied
note, `x/s` for a dead (muted) note, `@Chord ` before the event where a chord name
starts, a suffix `s`/`S`/`h`/`p` (`1/3s 4/3`) for a slide, shift slide, hammer-on or
pull-off to the next note on that string. A bar starting a repeat
begins with `|:`, one ending it ends with `:|xN`. Each bar appears once even if the
video shows it again for a repeat.

`techniques.json`: one entry per technique, left to right within a bar:

    [{"bar": 12, "string": 3, "from": 5, "to": 7, "kind": "slide"}, ...]

`bar` is the bar number in `tab.txt`, `string` 1 = high e, `from` and `to` the frets of
the two notes joined, `kind` one of `slide`, `hammer` or `pull`.

## Not covered

Clean drawings are easier than real videos. What the pipeline doesn't read, so the
cases don't draw it:

- chord names above a notation staff (only those just above the tab are read);
- a digit that appears only once or twice in a video can be misread (a lone 8 read as
  0): `techniques` has its 8s three times;
- tab that scrolls continuously (`scrolling` slides between windows).

No case has shift slides, bends, grace notes, `sl.` / `H` / `P` letters, a chord
diagram box or lyrics: real cases cover some of these.

## Real videos

Cases made from other people's videos are not in git. They live in `real-cases/<id>/`
at the root of the checkout (or of one above it; `VTT_REAL_CASES` overrides):
`case.json` (`url`) and `tab.txt`. They are not part of `cargo test` (`just test-real`,
`just new-case <url>`):

    cargo run --release -p vtt-pipeline --example real_cases            # all of them
    cargo run --release -p vtt-pipeline --example real_cases -- <id>    # one
    cargo run --release -p vtt-pipeline --example real_cases -- new <url>

Each video is downloaded once into `~/.cache/pickpocket/real-cases/`
(`VTT_REAL_CACHE` overrides), the whole pipeline runs and the differences from
`tab.txt` are shown. `new` writes what the pipeline reads now: check it against the
video and fix `tab.txt` by hand.
