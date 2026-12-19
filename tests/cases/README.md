# Test cases

One folder per YouTube video, named after the video id. Plain data, no code, so it
can be reused if the implementation changes.

- `case.json`: `url` (source, for reference only, tests never download), `time_tolerance`
  (seconds), and `pages`, the expected `[start, end]` seconds of each distinct tab page.
- `video.mp4`: small offline copy of the video, used as input for page detection:
  bottom third only (tab strip + section label), 960px wide, 4 fps, no audio:
  `ffmpeg -i video.mp4 -an -r 4 -vf "crop=1920:360:0:720,scale=960:-2" -c:v libx264 -crf 32 -preset slow out.mp4`
- `strips/page_NNN.png`: the cropped tab strip of each page, used as input for the OCR step.
- `bars.txt`: the expected tab, one bar per line: `bar N: <events>`, where an event is
  `fret/string` (string 1 = high e), `(f/s f/s ...)` for notes played together,
  `(f)/s` for a tied note, and `@Chord ` before the event where a chord name starts.
  Each bar appears once even if the video shows it again for a repeat.

To add a case, run the tool on the video, check `contact_sheet.jpg` and
`ocr_sheet.jpg` by hand, then add the small video, copy `frames/*_strip.png` and a corrected `bars.txt`.
