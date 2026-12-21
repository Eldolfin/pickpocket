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
  title: "Still Loving You",
  music: "Scorpions",
  arranged: "yunus guitarist - Still Loving You - Scorpions - Fingerstyle Guitar Tutorial + TAB & Lyrics",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#rehearsal("Intro")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @Em 0/6 3/1 3/2 4/3 @Em/D 0/4 3/1 3/2 4/3 | @Em/C 3/5 3/1 5/2 4/3 6/1 3/1 3/1 3/2 | 3/5 3/1 5/2 4/3 0/3 | @B7 2/5 2/1 4/2 2/3
  | @Em 0/6 3/1 5/2 @Em/D 4/3 0/4 3/1 3/2 4/3 | @Em/C 3/5 3/1 5/2 4/3 6/1 5/1 3/1 5/2 | 3/5 3/1 3/2 4/3 0/3 | @B7 2/5 2/3 4/2 2/3~ | 2/3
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
  |: e @Em (0/6 0/2) 2/5 2/4 2/5 0/3 2/5 2/4 2/3p 0/3 | (0/6 0/2) 2/5 2/4 2/5 0/3 2/5 2/4 0/2 | (0/6 3/1) 3/1 0/3 3/1 (0/2 3/1s) 2/1 0/3 0/1 | (0/6 0/2) 2/4 0/3 2/4 0/2 4/3s 3/3 0/3
  | @F (2/6 3/3) 4/5 4/4 4/5 3/3 4/5 4/4 4/5 | 2/6 4/5 4/4 4/5 3/3 2/3s 1/3 4/4 | @B7 (2/5 0/2) 1/4 2/3 1/4 0/2 1/4 2/3 1/4 | 2/5 1/4 2/3 1/4 0/2 1/4 2/3 :|x2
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
  | e @Em (0/6 2/4) 2/5 4/4h 5/4 @D (0/4 2/3) 5/4s 4/4 | @C (3/5 0/3) 4/4p 2/4 4/4s 3/4 4/4 | 3/5 2/4 4/4 0/3 2/3 0/3 | @B7 (2/5 2/3) 1/4 0/2 1/4 2/3 1/4
  | @Em (0/6 0/1) 0/3 0/2 2/1h 3/1 (0/4 5/1) 0/3 0/2 3/1p 2/1 | @C (3/5 3/1) 0/3 0/2 2/4 0/3 3/2 0/1 | 3/5 2/4 0/3 2/4 3/5 0/2 2/3p 0/3 2/4 | @B7 (2/5 2/3) 1/4 0/2 1/4 2/5 1/4 2/3 1/4 | 2/5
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
  |: e @Em (0/6 0/2) 2/5 2/4 2/5 0/3 2/5 2/4 2/3p 0/3 | (0/6 0/2) 2/5 2/4 2/5 0/3 2/5 2/4 0/2 | (0/6 3/1) 3/1 0/3 3/1 (0/2 3/1s) 2/1 0/3 0/1 | (0/6 0/2) 2/4 0/3 2/4 0/2 4/3s 3/3 0/3
  | @F (2/6 3/3) 4/5 4/4 4/5 3/3 4/5 4/4 4/5 | 2/6 4/5 4/4 4/5 3/3 2/3s 1/3 4/4 | @B7 (2/5 0/2) 1/4 2/3 1/4 0/2 1/4 2/3 1/4 | 2/5 1/4 2/3 1/4 0/2 1/4 2/3 :|x2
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
  | e @Em 0/6 0/3 0/2 0/3 (0/3 0/2 0/1) 0/3 0/1 0/3 | @C (3/5 3/1) 0/3 2/1 0/1 0/3 3/2 0/3 | @G (3/6 3/2) 0/4 3/2 3/2 0/4 0/2 0/3 2/3 | 0/4 2/3 3/2 2/3 (3/2 2/1) 2/3 3/2 2/3
  | @Em 0/6 2/4 0/3 2/4 (0/3 0/2) 0/2 2/4 | @Am (0/5 0/2h) 1/2 2/4 0/2 2/3 0/5 2/4 2/3 0/1 | @B (2/5 2/1) 1/4 0/2 0/2 0/2 2/1 3/1 | @Em 0/6 0/3 0/2 0/3 @D 0/4 0/1 2/3 2/1
  | @C (3/5 3/1) 2/1 0/3 0/1 1/2 0/3 0/2 | (3/5 0/3 1/2p) 0/2 (0/3 1/2p) 0/2 (0/3 1/2) 0/3 1/2 | @D (0/4 3/1) 2/1 2/3 0/1 (3/2 2/1) 2/3 3/2 | 0/4 0/2 0/2 0/2 0/2 2/3s 4/3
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
  | e @Em 0/6 3/1 3/2 4/3 @Em/D 0/4 3/1 5/2 4/3 | @Em/C 3/5 3/1 5/2 4/3 6/1 5/1 3/1 5/2 | 3/5 3/1 3/2 4/3 0/3 | @B7 2/5 2/1 4/2 2/3
  | @Em (0/6 0/1) 0/3 0/2 2/1h 3/1 @D (0/4 5/1) 0/3 0/2 3/1p 2/1 | @C (3/5 3/1) 0/3 0/2 2/4 0/3 3/2 0/1 | 3/5 2/4 0/3 2/4 3/5 0/2 2/3p 0/3 2/4 | @B7 (2/5 2/3) 1/4 0/2 1/4 2/5 1/4 2/3 1/4 | 2/5
  ```,
)

#rehearsal("Verse 3")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e @Em (0/6 0/2) 2/5 2/4 2/5 0/3 2/5 2/4 2/3p 0/3 | (0/6 0/2) 2/5 2/4 0/5h 2/5 0/4 2/4 0/2 | (0/6 3/1) 3/1 0/3 3/1 (0/2 3/1s) 2/1 0/3 0/1 | (0/6 0/2) 2/4 0/3 2/4 0/2 4/3s 3/3 0/3
  | @F (2/6 3/3) 4/5 4/4 4/5 3/3 4/5 4/4 4/5 | 2/6 4/5 4/4 4/5 3/3 2/3s 1/3 4/4 | @B7 (2/5 0/2) 1/4 2/3 1/4 0/2 1/4 2/3 1/4 | 2/5 1/4 2/3 1/4 0/2 1/4 2/3
  | @Em (0/6 3/1) 2/4 0/3 2/4 0/2 2/4 0/3 3/1 | (0/6 3/1) 2/4 0/3 2/4 0/2 2/4 0/3 0/2 | (0/6 3/1) 3/1 0/3 3/1 (0/2 3/1s) 2/1 0/3 0/1 | (0/6 0/1) 2/4 0/3 2/4 0/2 4/3s 3/3 0/3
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
  | e @Em (0/6 2/5 2/4) (0/6 0/5 0/4) (0/6 2/5 2/4s) 0/2 0/2 (x/6 x/5 x/4) @Am (0/5~ 1/2~) | (0/5 1/2) 2/4 0/2 2/3 0/5 2/4 2/3 0/1 | @B (2/5 2/1) 0/5 2/5 0/2 7/1 5/1 3/1 | @Em 0/6 0/3 0/2 0/3 0/4 0/1 2/3 2/1
  | @C (3/5 3/1) 2/1 0/3 0/1 1/2 0/3 0/2 | (3/5 0/3 1/2p) 0/2 (0/3 1/2p) 0/2 (0/3 1/2) 0/3 1/2 | (0/4 3/1) 2/1 2/3 0/1 (3/2 2/1) 2/3 3/2 | 0/4 0/2 3/1 3/1 2/1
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
  | e (0/6 2/1p) 0/1 0/3 0/2 0/3 0/1 0/3 0/2 0/3 | @C (3/5 0/1) 0/3 1/2 0/3 0/1 0/3 1/2 0/3 | @G (3/6 0/1) 3/2 0/2 2/3 0/2 0/4 0/3 3/2 | @D (0/4 2/3h) 4/3 2/3 0/4 0/2 3/1 3/1 2/1
  | (0/6 2/1p) 0/1 0/3 0/2 0/3 0/1 0/3 0/2 0/3 | (3/5 0/1) 0/3 1/2 0/3 0/1 2/1 3/1 5/1 | (0/3 5/1s) 7/1 0/2 7/1 0/2 0/3 0/2 5/1s 3/1 | @D (0/4 5/1) 2/3 3/2 2/3 3/1 3/1 2/1
  | (0/6 2/1p) 0/1 0/3 0/2 0/3 0/1 2/4 4/4 0/3 | (3/5 3/2) 2/4 1/2 2/4 3/5 2/4 0/3 2/4 | @G (3/6 0/1) 3/2 0/3 3/1 3/1 3/1 2/1 | @D 0/4 2/3 3/2 2/3 3/1 3/1 2/1
  | (0/6 2/1p) 0/1 0/3 0/2 0/3 0/1 0/3 0/2 0/3 | (3/5 0/1) 0/3 1/2 0/3 0/1 0/3 1/2 0/3 | 3/6 0/3 0/2 0/3 3/1 0/3 0/2 0/3 | 0/4 2/3 3/2 2/3 2/1 2/3 3/2 2/3 | (0/6 2/5 2/4 0/3 0/2 0/1) | (0/6 2/5 2/4 0/3 0/2 0/1)
  ```,
)
