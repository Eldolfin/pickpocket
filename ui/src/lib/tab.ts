// Parse `tab.txt` (see crates/vtt-core/src/typst.rs for the format) into bars of note
// slots, plus the playing order with repeats expanded. Lenient like the Rust side:
// tokens it doesn't know are ignored.

export type Note = {
  fret: number
  string: number // 1 = high e
  tied: boolean
  dead?: boolean // `x/5`: a dead (muted) string, fret 0
  technique?: Technique // `5/3h`: links to the next note on that string
  into?: Technique // the link arriving from the previous note on that string
}

/** `s` slide, `S` shift slide, `h` hammer-on, `p` pull-off (fretwork's suffixes). */
export type Technique = 's' | 'S' | 'h' | 'p'

export type Slot = {
  notes: Note[] // empty: rest
  bar: number // index into Score.bars
  start: number // character range of the slot's token(s) in the text line (-1: none)
  end: number
}

export type Bar = {
  number: number
  line: number // line index in the text
  bodyStart: number // offset of the bar's contents in that line
  section: string
  sectionStart: boolean // first bar of a section
  lineStart: boolean // first bar of a tab line (blank line before it in the text)
  repeatStart: boolean
  repeatEnd: number // times to play (0: no repeat end)
  chords: { slot: number; name: string }[]
  slots: Slot[]
}

export type Score = {
  bars: Bar[]
  order: Slot[] // playing order, repeats expanded
}

const BAR_LINE = /^(\s*bar\s+(\d+):)(.*)$/
const TOKEN = /\|:|:\|x(\d+)|@(\S+)|\((\d+)\)\/(\d+)([sShp]?)|(\d+)\/(\d+)([sShp]?)|x\/(\d+)|\(|\)/g

function parseBar(body: string, offset: number, bar: Omit<Bar, 'slots' | 'chords' | 'repeatStart' | 'repeatEnd'>, index: number): Bar {
  const out: Bar = { ...bar, repeatStart: false, repeatEnd: 0, chords: [], slots: [] }
  let group: Slot | null = null
  const slot = (start: number): Slot => ({ notes: [], bar: index, start, end: start })
  for (const m of body.matchAll(TOKEN)) {
    const at = offset + m.index
    const end = at + m[0].length
    if (m[0] === '|:') out.repeatStart = true
    else if (m[1]) out.repeatEnd = Math.max(1, parseInt(m[1]))
    else if (m[2]) out.chords.push({ slot: out.slots.length, name: m[2] })
    else if (m[0] === '(') {
      group = slot(at)
      out.slots.push(group)
    } else if (m[0] === ')') {
      if (group) group.end = end
      group = null
    } else {
      const tied = m[3] !== undefined
      const dead = m[9] !== undefined
      const note: Note = dead
        ? { fret: 0, string: parseInt(m[9]), tied: false, dead }
        : { fret: parseInt(tied ? m[3] : m[6]), string: parseInt(tied ? m[4] : m[7]), tied }
      const technique = (tied ? m[5] : m[8]) as Technique | undefined
      if (technique) note.technique = technique
      if (note.string < 1 || note.string > 6) continue
      if (group) {
        group.notes.push(note)
        group.end = end
      } else {
        const s = slot(at)
        s.end = end
        s.notes.push(note)
        out.slots.push(s)
      }
    }
  }
  out.slots = out.slots.filter((s) => s.notes.length > 0) // drop empty "()" groups
  for (const c of out.chords) c.slot = Math.min(c.slot, Math.max(0, out.slots.length - 1))
  if (out.slots.length === 0) out.slots.push({ notes: [], bar: index, start: -1, end: -1 }) // empty bar: a rest
  return out
}

export function parseTab(text: string): Score {
  const bars: Bar[] = []
  let section = ''
  let sectionStart = true
  let lineStart = true
  text.split('\n').forEach((raw, line) => {
    const trimmed = raw.trim()
    if (trimmed.startsWith('==')) {
      section = trimmed.replace(/^[=\s]+/, '').trim()
      sectionStart = true
      lineStart = true
      return
    }
    if (trimmed === '') {
      lineStart = true
      return
    }
    const m = raw.match(BAR_LINE)
    if (!m) return
    const bodyStart = m[1].length
    bars.push(
      parseBar(m[3], bodyStart, { number: parseInt(m[2]), line, bodyStart, section, sectionStart, lineStart }, bars.length),
    )
    sectionStart = false
    lineStart = false
  })

  // links (`1/3s 4/3`) run to the next note on the string, in reading order like fretwork
  const pending: (Technique | undefined)[] = []
  for (const b of bars)
    for (const s of b.slots)
      for (const n of s.notes) {
        const into = pending[n.string]
        if (into) n.into = into
        pending[n.string] = n.technique
      }

  // playing order: `:|xN` plays back from the last `|:` (or the previous repeat end)
  const order: Slot[] = []
  let from = 0
  for (let i = 0; i < bars.length; i++) {
    if (bars[i].repeatStart) from = i
    for (const s of bars[i].slots) order.push(s)
    const times = bars[i].repeatEnd
    if (times > 1) {
      for (let t = 1; t < times; t++) for (let j = from; j <= i; j++) for (const s of bars[j].slots) order.push(s)
      from = i + 1
    } else if (times === 1) from = i + 1
  }
  return { bars, order }
}
