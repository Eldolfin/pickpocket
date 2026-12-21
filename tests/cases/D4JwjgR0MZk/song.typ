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
  title: "Someone You Loved",
  music: "Lewis capaldi",
  arranged: "yunus guitarist - SOMEONE YOU LOVED - Lewis capaldi - Fingerstyle Guitar (TAB)",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#rehearsal("Intro")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e r | @C (3/5 0/1) 0/3 0/1 0/3 0/1 0/3 0/1 0/3 | @G (3/6 0/2) 0/3 0/2 0/3 0/2 0/3 0/2 0/3 | @Am (0/5 1/2) 2/3 1/2 2/3 1/2 2/3 1/2 2/3
  | @F (1/6 2/3) 3/4 2/3 3/4 2/3 3/4 0/3 | @C 3/5 0/3 0/3 2/4 0/3 2/4 0/3 2/4 | @G (3/6 2/3) 0/2 2/3 0/3 0/3h 2/3 0/3 2/4 | @Am 0/5 2/4 2/3 2/4 1/2 2/4 2/3 2/4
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
  | e @F 1/6 3/4 2/3 3/4 1/2 3/4 2/3 3/4 | @C 3/5 0/3 0/3 2/4 0/3 2/4 0/3 2/4 | @G (3/6 2/3) 0/2 2/3 0/3 0/3h 2/3 0/3 2/4 | @Am 0/5 2/4 2/3 2/4 1/2 2/4 2/3 2/4
  ```,
)

#rehearsal("Bridge")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @F 1/6 2/3 2/3 0/3 2/3 0/3 0/3 0/1 | @C 3/5 0/3 1/2 0/3 2/3 0/3 0/1 1/2h 3/2 | @G 3/6 0/3 3/2 0/3 2/3 0/3 0/3 3/2 | @Am 0/5 2/3 1/2 0/1 0/1 3/2 1/2 2/3
  | @F 3/4 2/3 1/2 0/3 2/3 0/3 0/3 0/1 | @C 3/5 0/3 1/2 0/3 2/3 0/3 0/1 1/2h 3/2 | @G 3/6 0/3 3/2 0/1 0/1 0/1 0/1 0/1 | @Am (0/5 0/1) 3/2 3/2 1/2 1/2h 3/2 3/2 3/2
  ```,
)

#rehearsal("Reff")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @F 3/4 2/3 1/2 1/2 0/1h 1/1 0/1 | @C 3/5 0/3 1/2 1/2 0/1h 1/1 0/1 | @G 3/6 0/3 1/2 1/2 1/1 0/3 0/1 | @Am 0/5 1/2 1/2 1/2 3/1 3/1 0/1
  | @F 3/4 2/3 1/2 1/2 0/1h 1/1 0/1 | @C 3/5 0/3 1/2 1/2 0/1h 1/1 0/1 3/2 | @G 3/6 0/3 0/1 0/1 0/1 0/1 0/1 0/1 | @Am (0/5 0/1) 3/2 3/2 1/2 1/2h 3/2 3/2 3/2
  ```,
)

#rehearsal("Verse 2")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @F 3/4 2/3 1/2 2/3 1/1 | @C 3/5 0/3 0/3 2/4 0/3 2/4 0/3 2/4 | @G (3/6 2/3) 0/2 2/3 0/3 0/3h 2/3 0/3 2/4
  | @Am 0/5 2/4 2/3 2/4 1/2 2/4 2/3 2/4 | @F 1/6 3/4 2/3 3/4 1/2 3/4 2/3 3/4 | @C 3/5 0/3 0/3 2/4 0/3 2/4 0/3 2/4
  | @G (3/6 2/3) 0/2 2/3 0/3 0/3h 2/3 0/3 2/4 | @Am 0/5 2/4 2/3 2/4 1/2 2/4 2/3 2/4 | @F 1/6 2/3 2/3 0/3 2/3 0/3 0/3 0/1
  | @C 3/5 0/3 1/2 0/3 2/3 0/3 0/1 1/2h 3/2 | @G 3/6 0/3 3/2 0/3 2/3 0/3 0/3 3/2 | @Am 0/5 2/3 1/2 0/1 0/1 3/2 1/2 2/3
  ```,
)

#rehearsal("Bridge")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @F 3/4 2/3 1/2 0/3 2/3 0/3 0/3 0/1 | @C 3/5 0/3 1/2 0/3 2/3 0/3 0/1 1/2h 3/2 | @G 3/6 0/3 3/2 0/1 0/1 0/1 0/1 0/1
  | @Am (0/5 0/1) 3/2 3/2 1/2 1/2h 3/2 3/2 3/2 | @F 3/4 2/3 1/2 1/2 0/1h 1/1 0/1 | @C 3/5 0/3 1/2 1/2 0/1h 1/1 0/1
  | @G 3/6 0/3 1/2 1/2 1/1 0/3 0/1 | @Am 0/5 1/2 1/2 1/2 3/1 3/1 0/1 | @F 3/4 2/3 1/2 1/2 0/1h 1/1 0/1
  | @C 3/5 0/3 1/2 1/2 0/1h 1/1 0/1 3/2 | @G 3/6 0/3 0/1 0/1 0/1 0/1 0/1 0/1 | @Am (0/5 0/1) 3/2 3/2 1/2 1/2h 3/2 3/2 3/2
  ```,
)

#rehearsal("Breakdown")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @F 3/4 2/3 1/2 2/3 1/1 | @Dm (0/4 3/1) 7/3 0/2 3/1 3/1 3/1 3/1 | @Am 0/5 3/1 0/3 3/1 0/1 0/3 0/1
  | @G 3/6 3/2 0/3 3/2 0/1 0/3 1/1 | 3/6 0/1 0/3 3/2 1/2 | @Dm (0/4 3/1) 7/3 0/2 3/1 3/1 3/1 3/1
  | @Am 0/5 3/1 3/1 3/1 0/1 0/1 0/1 | @G 3/6 3/2 3/2 (0/3 3/2) | r | r
  ```,
)
