#import "@preview/fretwork:0.2.0": *

// section labels as boxed rehearsal marks
#let rehearsal(name) = block(above: 6mm, below: 3mm, sticky: true, box(stroke: 0.8pt, inset: (x: 4pt, y: 3pt), text(size: 10pt, weight: 700, name)))
// time signature, tuning and capo under the title
#let sheet-info(info, capo: none) = block(below: 4mm, {
  text(size: 9pt, fill: luma(90), info)
  if capo != none {
    linebreak()
    text(size: 10pt, weight: 700, capo)
  }
})

#show: song.with(
  title: "I See The Light",
  music: "Tangled Rapunzel",
  arranged: "Easy FingerStyle • ChaNyle - 💗 I See The Light(Lyrics) - Tangled 💗Rapunzel - Fingerstyle Guitar Tutorial - Tabs &Chords,  Disney",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e 3/6 0/4 0/3 0/4 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/4 3/2 0/4 0/2 0/4 | 3/6 0/4 0/3 0/4 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/4 3/2 0/4 0/3 0/4
  |: (3/6 3/2) 0/4 1/2 0/4 (3/6 0/2) 0/3 0/4 | (0/4 2/3) 0/2 2/3 4/4 (3/6 0/3) 0/4 | (3/6 3/2) 0/4 1/2 0/4 (3/6 0/2) 0/3 0/4 | (0/4 2/3) 0/2 2/3 4/4 (3/6 0/3) 0/2 0/3
  | (3/5 0/1) 0/3 3/2 0/3 (3/5 1/2) 0/3 2/4 | (3/6 3/2) 3/1 3/2 0/3 (3/5 0/2) 0/3 (0/4 2/3) | (3/6 3/2) 0/4 0/3 1/2 (0/5 0/2) 2/4 0/3 | (0/5 2/3) 0/3 4/4 (3/5 4/4) :|x2
  | (3/5 3/1) 0/3 1/2 0/3 (3/5 1/2) 2/4 0/3 0/2 | (3/6 3/2) 0/3 0/4 3/6 0/4 0/3 2/3 | (0/4 2/3) 0/5 2/3 (0/4 3/2) 2/3 1/2 2/3 | (3/6 1/2) 0/4 0/3 0/2 3/6 0/3 0/1 2/1
  | (3/5 3/1) 0/3 1/2 0/3 (3/5 1/2) 2/4 0/3 0/2 | (3/6 3/2) 0/3 0/4 3/6 0/4 0/3 2/3 | (2/5 0/2) 1/4 2/3 1/2 (2/5 0/2) 1/4 2/3 | (0/6 0/3) 2/4 2/5 0/6 2/5 0/1 2/1
  | (3/5 3/1) 0/3 1/2 0/3 (3/5 1/2) 2/4 0/3 0/2 | (3/6 3/2) 0/3 0/4 3/6 0/4 0/3 2/3 | (2/5 0/2) 1/4 2/3 1/2 (2/5 0/2) 1/4 2/3 | (3/5 2/3) 0/4 0/3 0/4 0/3 0/4 | (4/5 4/3) (3/5 0/4 0/3)
  | (3/6 3/2) 0/4 1/2 0/4 (3/6 0/2) 0/3 0/4 | (0/4 2/3) 0/2 2/3 4/4 (3/6 0/3) 0/4 | (3/5 3/2) 2/4 0/3 1/2 (4/4 4/2) (0/4 2/3 0/2) 4/4 | (3/6 0/3) 0/4 0/3 2/3 (4/6 4/4 4/2) (3/6 0/3 0/2) 3/1
  ```,
)
