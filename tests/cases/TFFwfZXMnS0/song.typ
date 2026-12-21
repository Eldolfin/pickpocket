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
  title: "Nothing Else Matters",
  music: "Metallica",
  arranged: "yunus guitarist - Nothing Else Matters - Metallica - Fingerstyle Guitar Tutorial + TAB & Lyrics",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#rehearsal("Intro")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @Em 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 7/1
  | (0/6 7/1) 0/2 0/3 7/1p 0/1 0/2 0/3 | 0/6 0/3 (0/2 7/1) (0/2 8/1) 7/1h 8/1p 7/1s 5/1 | (0/2 7/1) 5/1s 3/1 5/2 | @Am (0/5 0/1) 5/3 5/2 2/1p 0/1 5/2 5/3
  | 0/5 5/3 5/2 0/1 (0/5 5/3 5/2 0/1) (2/5 5/3 5/2 0/1) | @C (3/5 5/3 5/2 0/1) 5/3 5/2 0/1 5/2 5/3 | @D (0/4 7/3 7/2 0/1) 7/3 7/2 0/1 7/2 7/3 | @Em 0/6 42/3 2/3 42/2 2/2 42/1 2/1 0/2 0/3
  | 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6 7/5 0/4 0/3 (8/2 7/1)
  | @D 5/5 7/4 (7/3 7/2) @C 3/5 5/4 (5/3 5/2) | @Em 0/6 7/5 0/4 0/3 (8/2 7/1) | 5/5 7/4 (7/3 7/2) @C 3/5 5/4 (5/3 5/2) | @Em 0/6 7/5 0/4 0/3 (8/2 7/1)
  | @D 5/5 5/1 7/2 7/3 @C 3/5 3/1 5/2 5/3 | @G 3/6 3/1 3/2 4/3 @B7 2/5 2/1 4/2 4/3 | @Em 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 3/6 2/6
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
  | e @Em 0/6 0/3 0/1 0/1 (0/2 0/1) 0/3 0/1 0/1 0/1 | @D (0/4 2/1p) 0/1 0/1 0/3 @C 3/5 0/3 3/6 2/6 | @Em 0/6 0/3 0/1 (0/2 0/1) 0/1 0/1 | @D (0/4 3/2) 3/2 0/1 0/3 @C 3/5 0/3 3/6 2/6
  | @Em 0/6 0/3 0/2 3/1 (0/2 3/1) 2/1 7/4 0/1 0/3 0/2 | @D (0/4 3/2) 3/2 0/1 0/3 3/5 0/3 0/2 | @G 3/6 0/3 3/1 (2/5 0/2 2/1) 2/1 3/1 0/3 2/1 | (0/6 2/1p) 0/1 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 3/6 2/6
  | @Em 0/6 0/3 0/1 0/1 (0/2 0/1) 0/1 0/1 0/3 | @D (0/4 2/1) 2/1s 3/1 0/1 @C 3/5 0/3 3/6 2/6 | @Em 0/6 0/3 0/1 0/1 (0/2 0/1) 0/3 0/1 0/1 0/2 | @D (0/4 3/2) 0/1 0/3 @C 3/5 0/3 3/6 2/6
  | @Em 0/6 5/1s 7/1 5/1 (0/2 3/1) 2/1 0/1 | @D (0/4 2/1) 2/1s 3/1 0/3 3/5 0/3 0/2 | @G 3/6 0/3 3/1 (2/5 0/2 2/1) 2/1 3/1 0/3 2/1 | (0/6 2/1p) 0/1 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 3/6 2/6
  | @Em 0/6 0/1 0/1 (0/2 0/1) 0/3 0/1 0/1 | @D (0/4 2/1) 2/1s 3/1 0/1 @C 3/5 0/3 3/6 2/6 | @Em 0/6 0/3 7/1 7/1 (0/2 7/1) 5/1 3/1 | @D (0/4 5/1) 5/1s 7/1 3/1 @C 3/5 0/3 3/6 2/6
  | @Em 0/6 0/3 3/1 3/1 (0/2 3/1) 0/3 2/1 0/3 0/1 | @D (0/4 2/1) 2/1s 3/1 0/1 3/5 0/3 0/2 | @G 3/6 0/3 3/1 (2/5 0/2 2/1) 2/1 3/1 0/3 2/1 | (0/6 2/1p) 0/1 0/3 0/2 0/1 0/2 0/3 | (3/5 0/3 4/2 0/1) @A (0/5 2/3 2/2 0/1)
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
  | e @D (0/4 2/3 3/2 2/1) 2/3 2/1 2/1 (2/3 3/2 2/1h) 3/1 2/1 0/1 2/1 | (3/5 3/1p) 0/1 0/3 4/2 @A 0/5 2/3 2/2 | @D (0/4 2/3 3/2 2/1) 2/3 2/1 2/1 (2/3 3/2 2/1h) 3/1 2/1 0/1 2/1 | (3/5 2/1h) 3/1 0/1 0/3 @A 0/5 2/3 2/2
  | @D (0/4 2/3 3/2 2/1) 2/3 2/1 2/1 | @Em (0/6 2/1p) 0/1 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 0/3
  ```,
)

#rehearsal("Interlude")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @Em (0/6 42/1) 0/2 0/3 44/1 0/2 0/3 | (0/6 4/1) 5/1 0/2 0/3 47/1 0/2 0/3 | @Am (0/5 8/1) 5/2 5/3 8/1 5/2 5/3 | 0/5 5/3 5/2 8/1 5/2 8/3
  | @C (3/5 0/1) 4/2 0/3 3/5 0/1 4/2 | @D (0/4 0/1) 3/2 2/3 0/4 0/1 3/2 | @Em (0/6 0/1) 0/2 0/3 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 0/3
  | @Em (0/6 42/1) 0/2 0/3 44/1 0/2 0/3 | (0/6 4/1) 5/1 0/2 0/3 47/1 0/2 0/3 | @Am (0/5 8/1) 5/2 5/3 8/1 5/2 5/3 | 0/5 5/3 5/2 8/1 5/2 5/3
  | @C (3/5 0/1) 4/2 0/3 3/5 0/1 4/2 | @D (0/4 0/1) 3/2 2/3 0/4 3/1 5/1 | @Em (0/6 3/1) 0/2 0/3 3/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 3/6 2/6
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
  | e @Em 0/6 0/3 0/1 0/1 (0/2 0/1) 0/1 0/1 0/3 | @D (0/4 2/1) 2/1s 3/1 0/1 @C 3/5 0/3 3/6 2/6 | @Em 0/6 0/3 0/1 0/1 (0/2 0/1) 0/3 0/1 0/1 0/2 | @D (0/4 3/2) 0/1 0/3 @C 3/5 0/3 3/6 2/6
  | @Em 0/6 5/1s 7/1 5/1 (0/2 3/1) 2/1 0/1 | @D (0/4 2/1) 2/1s 3/1 0/3 3/5 0/3 0/2 | @G 3/6 0/3 5/1s 7/1 (2/5 5/1) 5/1 5/1 0/2 5/1 | (0/6 5/1s) 7/1 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 3/6 2/6
  | @Em 0/6 0/3 0/3 (2/4 0/3) 0/3 0/3 | @D (0/4 2/3) 2/3s 4/3 0/3 @C 3/5 2/4 3/6 2/6 | @Em 0/6 0/3 0/1 0/1 (0/2 0/1) 0/2 0/3 | @D (0/4 2/3) 0/2 0/2 @C 3/5 2/4 3/6 2/6 | @Em 0/6 2/4 0/2 0/2 (0/3 0/2) 2/3 0/3
  | @D (0/4 2/3) 2/3s 4/3 0/3 @C 3/5 2/4 0/3 | @G 3/6 0/4 0/2 @B7 (2/5 2/3) 2/3 2/3 4/4 2/3 | @Em (0/6 2/3s) 4/3 2/4 4/3 0/1 0/2 0/3 | @C (3/5 0/3 4/2 0/1) @A (0/5 2/3 2/2 0/1)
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
  |: e @D (0/4 2/3 3/2 2/1) 2/3 2/1 2/1 (2/3 3/2 2/1h) 3/1 2/1 0/1 2/1 | (3/5 3/1p) 0/1 0/3 4/2 @A 0/5 2/3 2/2 | @D (0/4 2/3 3/2 2/1) 2/3 2/1 2/1 (2/3 3/2 2/1h) 3/1 2/1 0/1 2/1 | (3/5 2/1h) 3/1 0/1 0/3 @A 0/5 2/3 2/2 :|x2
  | @D (0/4 2/3 3/2 2/1) 2/3 2/1 2/1 | @Em (0/6 2/1p) 0/1 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 7/1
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
  | e @Em (0/6 7/1) 0/2 0/3 7/1p 0/1 0/2 0/3 | 0/6 0/3 (0/2 7/1) (0/2 8/1) 7/1h 8/1p 7/1s 5/1 | 0/2 5/1s 3/1 5/2
  | (0/6 0/1) 0/3 0/2 0/1 0/2 0/3 | 0/6 0/3 0/2 0/1 0/2 0/3 | 0/6
  ```,
)
