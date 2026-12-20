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
  title: "The Winner Takes It All",
  music: "ABBA",
  arranged: "yunus guitarist - The Winner Takes It All - ABBA - Fingerstyle Guitar Tutorial + TAB & Lyrics",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#rehearsal("Intro")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  |: e @G 5/4 7/3 8/1 7/3 5/4 7/1 7/3 5/4 | 5/1 7/3 5/4 8/2 @B7 6/5 0/3 7/2 0/3 | @Em 7/5 0/3 5/1 0/3 7/5 8/2 0/3 7/5 | 7/2 0/3 7/5 5/2 @E 6/4 7/3 5/2 7/3
  | @Am 7/4 9/3 10/1 9/3 7/4 8/1 9/3 7/4 | 7/1 9/3 7/4 10/2 9/3 7/4 8/2 9/3 | @D 5/5 7/4 8/2 7/4 5/5 7/2 7/4 5/5 | 5/2 7/4 5/5 7/3 7/4 5/5 7/4 7/3~ :|x2 7/3~
  ```,
)

#rehearsal("Verse 1")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e 7/3 3/2 0/1 2/1 3/1 | @G (3/6 0/2) 0/4 0/3 0/4 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/4 0/2 1/2 3/2 0/1 | @D/F# (2/6 0/1) 0/4 2/3 0/4 3/2 0/4 2/3 0/4 | 2/6 0/4 2/3 0/4 3/2 1/2 0/2 2/3
  | @Am (0/5 1/2) 2/4 2/3 2/4 1/2 2/4 2/3 2/4 | 0/5 2/4 3/2 2/4 1/2 0/2 2/3 | @D7 (0/4 1/2) 2/3 1/2 2/3 2/1 2/3 1/2 2/3 | 0/4 2/3 1/2 2/3 3/2 0/1 2/1
  | @G (3/6 3/1) 0/2 0/4 0/3 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/4 0/2 1/2 3/2 0/1 | @D/F# (2/6 0/1) 0/4 2/3 0/4 3/2 0/4 2/3 0/4 | 2/6 0/4 2/3 0/4 3/2 1/2 0/2 2/3
  | @Am (0/5 1/2) 2/4 2/3 2/4 1/2 2/4 2/3 2/4 | 0/5 2/4 2/3 2/4 3/2 1/2 0/2 2/3 | @D7 (0/4 1/2) 2/3 1/2 2/3 2/1 2/3 1/2 2/3 | 0/4 2/3 1/2 3/2 3/2 8/1 8/1 7/1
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
  | e @G (3/6 7/1) 0/4 0/3 0/4 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/2 @B7 (2/5 0/2) 5/1 5/1 3/1 | @Em (0/6 3/1) 2/4 0/3 2/4 0/2 2/4 0/3 2/4 | 0/6 2/4 0/3 0/1 @E (6/4 0/1) 10/1 10/1 8/1
  | @Am (0/5 8/1) 5/3 5/2 5/3 8/1 5/3 5/2 5/3 | 0/5 5/3 8/1 5/3 7/1 5/1 7/1 | @D (0/4 8/1) 7/3 7/2 7/3 8/1 7/3 7/2 7/3 | 0/4 3/2 0/1 2/1 3/1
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
  | e @G (3/6 0/2) 0/4 0/3 0/4 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/4 0/2 1/2 3/2 0/1 | @D/F# (2/6 0/1) 0/4 2/3 0/4 3/2 0/4 2/3 0/4 | 2/6 0/4 2/3 0/4 3/2 1/2 0/2 2/3
  | @Am (0/5 1/2) 2/4 2/3 2/4 1/2 2/4 2/3 2/4 | 0/5 2/4 2/3 2/4 3/2 1/2 0/2 2/3 | @D7 (0/4 1/2) 2/3 1/2 2/3 2/1 2/3 1/2 2/3 | 0/4 2/3 1/2 2/3 3/2 0/1 2/1
  | @G (3/6 3/1) 0/2 0/4 0/3 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/4 0/2 1/2 3/2 0/1 | @D/F# (2/6 0/1) 0/4 2/3 0/4 3/2 0/4 2/3 0/4 | 2/6 0/4 2/3 0/4 3/2 1/2 0/2 2/3
  | @Am (0/5 1/2) 2/4 2/3 2/4 1/2 2/4 2/3 2/4 | 0/5 2/4 3/2 2/4 1/2 0/2 2/3 | @D7 (0/4 1/2) 2/3 1/2 2/3 2/1 2/3 1/2 2/3 | 0/4 2/3 1/2 3/2 3/2 8/1 8/1 7/1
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
  | e @G (3/6 7/1) 0/4 0/3 0/4 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/2 @B7 (2/5 0/2) 5/1 5/1 3/1 | @Em (0/6 3/1) 2/4 0/3 2/4 0/2 2/4 0/3 2/4 | 0/6 2/4 0/3 0/1 @E (6/4 0/1) 10/1 10/1 8/1
  | @Am (0/5 8/1) 5/3 5/2 5/3 8/1 5/3 5/2 5/3 | 0/5 5/3 8/1 5/3 7/1 5/1 7/1 | @D (0/4 8/1) 7/3 7/2 7/3 8/1 7/3 7/2 7/3 | 0/4 7/3 7/2 7/3 7/3 8/1 8/1 7/1
  | @G (3/6 7/1) 0/4 0/3 0/4 0/2 0/4 0/3 0/4 | 3/6 0/4 0/3 0/2 @B7 (2/5 0/2) 5/1 5/1 3/1 | @Em (0/6 3/1) 2/4 0/3 2/4 0/2 2/4 0/3 2/4 | 0/6 2/4 0/3 0/1 @E (6/4 0/1) 10/1 10/1 8/1
  | @Am (0/5 8/1) 5/3 5/2 5/3 8/1 5/3 5/2 5/3 | 0/5 5/3 8/1 5/3 7/1 5/1 7/1 | @D (0/4 8/1) 7/3 7/2 7/3 8/1 7/3 7/2 7/3 | 0/4 7/3 7/2 7/3 8/1 7/3 7/2 7/3
  ```,
)

#rehearsal("Outro")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  |: e @G 5/4 7/3 8/1 7/3 5/4 7/1 7/3 5/4 | 5/1 7/3 5/4 8/2 @B7 6/5 0/3 7/2 0/3 | @Em 7/5 0/3 5/1 0/3 7/5 8/2 0/3 7/5 | 7/2 0/3 7/5 5/2 @E 6/4 7/3 5/2 7/3
  | @Am 7/4 9/3 10/1 9/3 7/4 8/1 9/3 7/4 | 7/1 9/3 7/4 10/2 9/3 7/4 8/2 9/3 | @D 5/5 7/4 8/2 7/4 5/5 7/2 7/4 5/5 | 5/2 7/4 5/5 7/3 7/4 5/5 7/4 7/3 :|x2
  ```,
)
