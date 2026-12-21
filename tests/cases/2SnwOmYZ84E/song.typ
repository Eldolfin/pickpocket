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
  title: "Just the two of us",
  music: "Grover Washington Jr/ Bill Withers",
  arranged: "Kenneth Acoustic - Just the two of us - Grover Washington Jr/ Bill Withers | Fingerstyle Guitar | TAB + Chords + Lyrics",
)

#sheet-info("Time: 4/4  ·  Tuning: Standard (E A D G B E)")

#rehearsal("Intro")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e r | @Cmaj7 (3/5 5/4 4/3 3/2h) 5/2 (5/2 3/1) (x/6 x/5) 3/5 (x/5 x/4 x/3 x/2) @B7 (2/5 4/4 2/3 4/2) (x/5 x/4 x/3 x/2) (2/5 4/4 2/3 4/2) | (7/5 0/4 7/3 8/2) (6/5 8/4 6/3 7/2) (5/5 7/4 5/3 6/2) @G (3/6 5/4 4/3 3/2)
  | 0/6 @Em (4/3 5/2 3/1) (x/6 x/3 x/2 x/1) (0/6 4/3 5/2 3/1) (x/6 x/3 x/2 x/1) 0/6 (4/3 5/2 3/1) (12/3 12/2 12/1) | @Cmaj7 (3/5 5/4 4/3 3/2h) 5/2 (5/2 3/1) (x/6 x/5) 3/5 (x/5 x/4 x/3 x/2) @B7 (2/5 4/4 2/3 4/2) (x/5 x/4 x/3 x/2) (2/5 4/4 2/3 4/2)
  | (7/5 0/4 7/3 8/2) (6/5 8/4 6/3 7/2) (5/5 7/4 5/3 6/2) @G (3/6 5/4 4/3 3/2) | @Cmaj7 (3/5 5/4 4/3 3/2h) 5/2 (5/2 3/1) (x/6 x/5) 3/5 (x/5 x/4 x/3 x/2) @B7 (2/5 4/4 2/3 4/2) (x/5 x/4 x/3 x/2) (2/5 4/4 2/3 4/2)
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
  | e @Cmaj7 3/5 0/3 (x/6 x/5 0/3) (3/5 0/3) @B7 (2/5 4/4) 4/4 0/3 (x/6 x/5) 2/3 7/4 2/3s 4/3 | 0/6 (1/4 2/3 0/2h) 3/2 0/1 @Dm 0/4 (4/3s 3/2) @G (3/6 0/3 0/2) 2/3 0/3
  | @Cmaj7 3/5 3/5 (x/6 x/5 0/2) 2/3 0/3 @B7 (2/5 2/3) 0/3 0/2 (x/6 x/5) 3/3s 2/3 | @Em (0/6 2/3) 0/3 2/4 (x/6 x/5) 0/6 (x/6 x/5) 0/4h 2/4 0/3 0/4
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
  | e @Cmaj7 (3/5 2/3) 0/3 0/3 (x/6 x/5) 3/5 2/5 @B7 1/4 (x/6 x/5 2/3) (2/5 0/3)
  | @Em (0/6 0/3h) 2/3p 0/3 2/4 (x/6 x/5) 0/6 (x/6 x/5) (2/3s 3/2s) (4/3 5/2) (0/3 0/2) | @Cmaj7 (3/5 0/3 0/2 0/1) (0/3 3/2) (0/3 3/2) (x/6 x/5) 3/5 @B7/E 2/5 1/4 (x/6 x/5 2/3 3/2) (1/4 2/3 3/2)
  | @Em (0/6 0/1) 0/1 @Esus4/Eb 3/2 1/4 3/2 @Dm (0/4 0/3 0/2) @G (3/6 2/3) 0/3 | @Cmaj7 (3/5 0/3h) 2/3p 0/3 0/3 (x/6 x/5) 3/5 @B7 2/5 1/4 (x/6 x/5 2/3p) 0/3 2/4 | @Em 0/6 0/4 (x/6 x/5) 2/4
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
  | e (x/5 x/4 x/3 x/2 x/1) 12/6 | @Cmaj7 3/5 0/3 (x/6 x/5 0/3) (3/5 0/3) @B7 (2/5 4/4) 4/4 0/3 (x/6 x/5) 2/3 7/4 2/3s 4/3 | 0/6 (1/4 2/3 3/2p) 0/2 0/1 @Dm 0/4 (4/3s 3/2s) @G (3/6 0/3 0/2) 2/3 0/3
  | @Cmaj7 3/5 3/5 (x/6 x/5 0/2) 2/3p 0/3 @B7 (2/5 2/3) 0/3 0/2 (x/6 x/5) 3/3s 2/3 | @Em (0/6 2/3) 0/3 2/4 (x/6 x/5) 0/6 0/4h 2/4 0/3 (12/2 12/1) 0/4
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
  | e @Em (0/6 0/1) 3/2 @Esus4/Eb 0/1 1/4 3/2s 5/2 @Dm (0/4 0/1) 5/2 @G (3/6 0/2) 2/3p 0/3
  | @Em 0/6 2/3 0/3 2/4 (x/6 x/5) 0/6 (x/6 x/5) (2/3s 3/2s) (4/3 5/2) (0/3 0/2) | @Cmaj7 (3/5 0/3 0/2 0/1) (0/3 3/2) (0/3 3/2) (x/6 x/5) 3/5 @B7/E 2/5 (2/3 0/2 0/1) (x/6 x/5 2/3 3/2) (2/5 0/1)
  | @Em (0/6 3/1) 3/1 @Esus4/Eb 0/1 1/4 3/2 @Dm (0/4 2/3) @G (3/6 2/3) 0/3 | @Cmaj7 (3/5 0/3h) 2/3p 0/3 0/3 (x/6 x/5) 3/5 @B7 2/5 1/4 (x/6 x/5 2/3p) 0/3 2/4 | @Em 0/6 0/4 (x/6 x/5) 2/4
  ```,
)

#rehearsal("Solo")

#tab(
  tuning: tunings.standard,
  time: (4, 4),
  show-time: false,  // printed on the first section only
  theme: theme(staff-space: 2.5mm),
  warn: false,  // rhythm is approximated (all eighths)
  ```
  | e (x/5 x/4 x/3 x/2 x/1) 12/6 | @Cmaj7 (3/5 0/2) 2/3 0/3 (x/6 x/5) 2/4 @B7 (2/5 0/2) 2/3 0/2 (x/6 x/5) 0/5 | (1/5 3/4 2/3) 0/3 3/4 (x/6 x/5) 0/4 @A5 (0/5 2/4 2/3) 0/5 (x/6 x/5) 0/5
  | (4/6 3/1) 6/2 4/2 (x/6 x/5) 5/3 @G (3/6 3/1) 6/2 3/1 (x/6 x/5) 6/2 | @Cmaj7 (3/5 5/4 4/3 5/2) (5/2 3/1) (x/6 x/5) @Dm/F (3/4 2/3 3/2) 3/4 (x/6 x/5) 0/4
  | @Cmaj7 (3/5 5/4 4/3 3/2h) 5/2 (5/2 3/1) (x/6 x/5) 3/5 (x/5 x/4 x/3 x/2) @B7 (2/5 4/4 2/3 4/2) (x/5 x/4 x/3 x/2) (2/5 4/4 2/3 4/2)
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
  | e @Cmaj7 (3/5 5/4 4/3 5/2) (5/2 3/1) @Dm05/F (x/6 x/5) (8/5 10/1) | (x/5 x/4 x/3 x/2 x/1) 12/6 | @Cmaj7 (3/5 5/4 4/3 3/2h) 5/2 (5/2 3/1) (x/6 x/5) 3/5 (x/5 x/4 x/3 x/2) @B7 (2/5 4/4 2/3 4/2) (x/5 x/4 x/3 x/2) (2/5 4/4 2/3 4/2)
  | (7/5 0/4 7/3 8/2) (6/5 8/4 6/3 7/2) (5/5 7/4 5/3 6/2) @G (3/6 5/4 4/3 3/2) | @Cmaj7 (3/5 5/4 4/3 3/2h) 5/2 (5/2 3/1) (x/6 x/5) 3/5 (x/5 x/4 x/3 x/2) @B7 (2/5 4/4 2/3 4/2) (x/5 x/4 x/3 x/2) (2/5 4/4 2/3 4/2) | 0/6 @Em (4/3 5/2 3/1) (x/6 x/3 x/2 x/1) (0/6 4/3 5/2 3/1) (x/6 x/3 x/2 x/1) 0/6 (4/3 5/2 3/1) (12/3 12/2 12/1)
  | @Em (0/6 12/2 12/1) | (0/6 12/2 12/1)
  ```,
)
