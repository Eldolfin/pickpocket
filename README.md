# video-to-tab

YouTube guitar tutorial with an on-screen tab → printable tab (Typst + PDF, using the
[`fretwork`](https://typst.app/universe/package/fretwork) package).

    uv run video-to-tab https://www.youtube.com/watch?v=K643ZIiG-18

Output in `work/<video id>/`: `<song>.pdf` and `<song>.typ`, plus `tab.txt` (the tab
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

    uv run pytest      # ~30 s, offline, data in tests/cases (see its README)
