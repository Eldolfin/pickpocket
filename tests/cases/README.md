# Test cases

One folder per YouTube video, named after the video id. Plain data, no code, so it
can be reused if the implementation changes.

- `case.json`: `url`, `title`, `time_tolerance` (seconds), and `pages`, the expected
  `[start, end]` seconds of each distinct tab page shown in the video.
- `strips/page_NNN.png`: the cropped tab strip of each page, used as input for the OCR step.
- `bars.txt`: the expected tab, one bar per line: `bar N: <events>`, where an event is
  `fret/string` (string 1 = high e), `(f/s f/s ...)` for notes played together,
  `(f)/s` for a tied note, and `@Chord ` before the event where a chord name starts.
  Each bar appears once even if the video shows it again for a repeat.

To add a case, run the tool on the video, check `contact_sheet.jpg` and
`ocr_sheet.jpg` by hand, then copy `frames/*_strip.png` and a corrected `bars.txt`.
