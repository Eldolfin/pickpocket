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
  title: "Fly Me To The Moon",
  arranged: "yunus guitarist - FLY ME TO THE MOON - (Easy) Fingerstyle Guitar Tutorial TAB + Chord + Lyric",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @Em (0/6 3/1) 0/3 2/1 0/1 3/2 1/2 | @Am 0/5 0/3 3/2 0/1 3/1 2/1 | @D 0/4 2/3 0/1 3/2 1/2 0/2 | @G 3/6 0/4 0/3 0/4
  | @C (3/5 0/1) 3/2 1/2 0/2 2/3 | @Am 0/5 0/2 1/2 0/1 | @B (2/5 4/2) 4/4 5/3 4/3 2/3 0/3 | @Em 0/6 2/4 0/3 0/3
  | @Am (0/5 0/3) 0/1 0/1 0/3 1/2 | @D 0/4 2/3 2/1 3/1 2/1 | @G (3/6 3/2) 0/4 0/3 0/4 | @E 0/6 2/4 1/3 0/3
  | @Am (0/5 0/3) 1/2 1/2 2/4 0/3 | @D 0/4 2/3 0/1 3/2 1/2 | @G 3/6 0/2 0/4 0/3 | @B 2/5 4/4 4/3 4/2
  | @Em (0/6 3/1) 0/3 2/1 0/1 3/2 1/2 | @Am 0/5 0/3 3/2 0/1 3/1 2/1 | @D 0/4 2/3 0/1 3/2 1/2 0/2 | @G 3/6 0/4 0/3 0/4
  | @C (3/5 0/1) 3/2 1/2 0/2 2/3 | @Am 0/5 0/2 1/2 0/1 | @B (2/5 4/2) 4/4 5/3 4/3 2/3 0/3 | @Em 0/6 2/4 0/3 0/3
  | @Am (0/5 0/3) 0/1 0/1 0/3 1/2 | @D 0/4 2/3 2/1 3/1 2/1 | @G (3/6 7/1) 0/3 0/2 0/3 | @E 0/6 1/3 0/2 7/1
  | @Am (0/5 7/1) 3/1 3/1 5/3 5/2 | @D 0/4 2/3 2/1 3/1 3/1 5/1 | @G (3/6 3/1) 0/3 0/2 0/3 | @G (3/6 0/4) | r
  ```,
)
