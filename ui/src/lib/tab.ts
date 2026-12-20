// Parse `tab.txt` (see crates/vtt-core/src/typst.rs for the format) into bars of note
// slots, plus the playing order with repeats expanded. Lenient like the Rust side:
// tokens it doesn't know are ignored.

export type Note = { fret: number; string: number; tied: boolean } // string 1 = high e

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
const TOKEN = /\|:|:\|x(\d+)|@(\S+)|\((\d+)\)\/(\d+)|(\d+)\/(\d+)|\(|\)/g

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
      const note = { fret: parseInt(tied ? m[3] : m[5]), string: parseInt(tied ? m[4] : m[6]), tied }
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
