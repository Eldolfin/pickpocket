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
  title: "Excerpts",
  music: "Synthetic techniques",
  arranged: "pickpocket - Excerpts - Synthetic techniques - Synthetic test video",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#rehearsal("Intro")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e (0/3 7/1h) 8/1 0/2 5/1h 7/1 0/2 3/1h 5/1 | @D 0/4 2/1h 3/1 2/1 3/2 2/3 3/2
  | (0/3 7/1h) 8/1 0/2 5/1h 7/1 0/2 3/1h 5/1 | @Em (0/6 0/2) 0/3 0/1 3/2 0/6 0/2 0/3 0/2h 3/2 | @C 3/5 1/2 0/3 0/2 3/5 2/3 0/2h 1/2 | (0/3 7/1h) 8/1 0/2 5/1h 7/1 0/2 3/1h 5/1
  ```,
)

#rehearsal("Verse")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @Am 0/5 2/4 (2/3 1/2) 0/2 1/2 @C 3/5 2/4 (0/3 1/2) 0/2 2/3s 4/3 | @G 3/6 0/4 (0/4 0/3 0/2) 0/2 0/2 @Em 0/6 0/3 (2/4 2/3) 2/3s 4/3 | @G 3/6 0/4 (0/4 0/3) 0/2 0/2 @Em (0/6 3/2) 3/2 (0/3 3/2) 3/2 4/3s 2/3
  ```,
)

#rehearsal("Chorus")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @Am 0/5 (2/3s 3/2s) (4/3 5/2) (x/6 x/5) (0/5 4/3 5/2) (4/3s 5/2s) (2/3 3/2) (x/6 x/5 2/3 3/2) (0/5 2/3 3/2) | (0/5 2/3 3/2p) 1/2 (x/6 x/5 2/3 1/2) 0/5 0/5 @G (3/6 0/4 0/3 0/2) (x/6 x/5) (3/6 0/4 0/3 0/2) | @Am 0/5 (2/3s 3/2s) (4/3 5/2) (x/6 x/5) (0/5 4/3 5/2) (4/3s 5/2s) (2/3 3/2) (x/6 x/5 2/3 0/2) (0/5 2/3 1/2)
  | (0/5 0/2) 2/3 (x/6 x/5 2/3 0/2h) 1/2 0/5 0/5 @G (3/6 0/4 0/3 0/2) (x/6 x/5) (3/6 0/4 0/3 0/2) | (0/5 2/3 3/2p) 1/2 (x/6 x/5 2/3 1/2) 0/5 0/5 @G (3/6 2/4) (x/6 x/5 2/4) (0/6 0/3) | @F (1/6 0/2) (x/6 x/5) @G (3/6 0/4 0/3 1/2p) 0/2 0/2 (x/6 x/5 0/2) @Am/D (0/4 1/2)
  ```,
)
