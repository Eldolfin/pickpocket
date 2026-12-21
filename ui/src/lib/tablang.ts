// CodeMirror 6 support for the `tab.txt` format (see crates/vtt-model/src/tabtext.rs):
// syntax highlighting, section folding, lint and chord-name completion.
//
//   == Intro
//   bar   1: |: @G 5/4 7/3 (3/6 0/2) 8/1
//   bar   2: (7)/3 0/3 :|x2
//   bar   3: 1/3s 4/3 5/2h 7/2 7/2p 5/2   (slide, hammer-on, pull-off)
//   bar   4: (x/6 x/5 0/4) 2/4             (dead notes)

import type { Completion, CompletionContext, CompletionResult } from '@codemirror/autocomplete'
import { HighlightStyle, StreamLanguage, foldService, syntaxHighlighting } from '@codemirror/language'
import type { Diagnostic } from '@codemirror/lint'
import type { EditorState, Text } from '@codemirror/state'
import { tags } from '@lezer/highlight'

// --- highlighting ------------------------------------------------------------------

type TokState = { bar: boolean; note: boolean }

export const tabLanguage = StreamLanguage.define<TokState>({
  name: 'tab',
  startState: () => ({ bar: false, note: false }),
  token(stream, state) {
    // a technique suffix right after a note: `1/3s`
    const afterNote = state.note
    state.note = false
    if (afterNote && stream.match(/^[sShp](?=[\s)]|$)/)) return 'operator'
    if (stream.sol()) {
      state.bar = false
      if (stream.match(/^\s*==.*/)) return 'heading'
      if (stream.match(/^\s*bar\s*[+-]?\d+\s*:/)) {
        state.bar = true
        return 'meta'
      }
    }
    if (stream.eatSpace()) return null
    if (!state.bar) {
      stream.skipToEnd()
      return 'invalid'
    }
    if (stream.match('|:') || stream.match(/^:\|x\d*/)) return 'keyword'
    if (stream.match(/^@\S+/)) return 'atom'
    if (stream.match(/^\(\d+\)\/\d+/)) {
      state.note = true
      return 'comment' // tied note
    }
    if (stream.match(/^\d+\/\d+/)) {
      state.note = true
      return 'number'
    }
    if (stream.match(/^x\/\d+/)) {
      state.note = true // (lint flags a technique on it)
      return 'number' // dead note
    }
    if (stream.match(/^[()]/)) return 'bracket'
    stream.match(/^[^\s()]+/) || stream.next()
    return 'invalid'
  },
  languageData: { closeBrackets: { brackets: ['('] } },
})

export const tabHighlight = syntaxHighlighting(
  HighlightStyle.define([
    // colors from the app's palette (ui/src/app.css): one meaning per hue, no bold
    { tag: tags.heading, color: 'var(--color-accent)', fontWeight: '500' }, // accent
    { tag: tags.meta, color: 'var(--syntax-dim)' }, // dim, bar labels
    { tag: tags.keyword, color: 'var(--syntax-repeat)' }, // sky-300, repeats
    { tag: tags.atom, color: 'var(--syntax-chord)' }, // rose-300, chords
    { tag: tags.operator, color: 'var(--syntax-technique)' }, // violet-300, slides, hammer-ons, pull-offs
    { tag: tags.comment, color: 'var(--color-fg-3)' }, // fg-3
    { tag: tags.number, color: 'var(--color-fg)' }, // fg
    { tag: tags.bracket, color: 'var(--color-fg-2)' }, // fg-2
    { tag: tags.invalid, color: 'var(--color-negative)' }, // negative
  ]),
)

// --- folding: a `== Section` heading folds down to the next one ------------------------

const isHeading = (line: string) => line.trimStart().startsWith('==')

export const tabFolding = foldService.of((state: EditorState, lineStart: number) => {
  const doc = state.doc
  const first = doc.lineAt(lineStart)
  if (!isHeading(first.text)) return null
  let end = first.to
  for (let n = first.number + 1; n <= doc.lines; n++) {
    const line = doc.line(n)
    if (isHeading(line.text)) break
    if (line.text.trim()) end = line.to
  }
  return end > first.to ? { from: first.to, to: end } : null
})

// --- lint: a port of the strict parser in tabtext.rs ---------------------------------

type Token = { text: string; from: number; to: number }

/** `(7)/3 ...`: a tied single note rather than a chord group. */
function isTiedNote(s: string) {
  const word = s.split(' ')[0]
  const i = word.indexOf(')')
  return i >= 0 && word.slice(i + 1).startsWith('/') && /^\d*$/.test(word.slice(1, i))
}

/** Index of the `)` closing the `(` at the start of `s`, or -1. */
function matchingParen(s: string) {
  let depth = 0
  for (let i = 0; i < s.length; i++) {
    if (s[i] === '(') depth++
    else if (s[i] === ')' && --depth === 0) return i
  }
  return -1
}

/** Bar content split into tokens (a `(3/6 0/2)` group is one token), with document offsets. */
function tokenize(content: string, offset: number): Token[] {
  const out: Token[] = []
  let pos = 0
  for (;;) {
    while (pos < content.length && /\s/.test(content[pos])) pos++
    if (pos >= content.length) return out
    const s = content.slice(pos)
    let end: number
    if (s.startsWith('(') && !isTiedNote(s)) {
      const i = matchingParen(s)
      end = i < 0 ? s.length : i + 1
    } else {
      const i = s.indexOf(' ')
      end = i < 0 ? s.length : i
    }
    out.push({ text: s.slice(0, end), from: offset + pos, to: offset + pos + end })
    pos += end
  }
}

const UINT = /^\+?\d+$/
const TECHNIQUES: Record<string, string> = { s: 'slide', S: 'shift slide', h: 'hammer-on', p: 'pull-off' }

/** A note read by the lint, for the checks that look at the next note on the string. */
type LintNote = { fret: number; string: number; technique: string; dead: boolean; from: number; to: number }

function noteProblem(s: string): { message: string; severity: 'error' | 'warning' } | null {
  const bad = { message: `bad note "${s}" (expected fret/string, e.g. 3/2)`, severity: 'error' as const }
  const slash = s.indexOf('/')
  if (slash < 0) return bad
  let fret = s.slice(0, slash)
  let string = s.slice(slash + 1)
  const tied = fret.startsWith('(') && fret.endsWith(')')
  if (tied) fret = fret.slice(1, -1)
  const suffix = string.match(/^\+?\d+(\D.*)$/)?.[1]
  if (suffix !== undefined) {
    if (!Object.hasOwn(TECHNIQUES, suffix))
      return { message: `unknown technique "${suffix}" (s: slide, S: shift slide, h: hammer-on, p: pull-off)`, severity: 'error' }
    string = string.slice(0, -suffix.length)
  }
  if (fret === 'x' && UINT.test(string)) {
    if (tied) return { message: `a dead note can't be tied: "${s}"`, severity: 'error' }
    if (suffix !== undefined) return { message: `a dead note can't slide, hammer or pull: "${s}"`, severity: 'error' }
    fret = '0'
  }
  if (!UINT.test(fret) || !UINT.test(string)) return bad
  const st = Number(string)
  if (st < 1 || st > 6) return { message: `string ${st} doesn't exist (1 = high e … 6 = low E)`, severity: 'warning' }
  if (Number(fret) > 24) return { message: `fret ${Number(fret)} is unusually high`, severity: 'warning' }
  return null
}

/** Diagnostics for a bar's content; returns the number of events (notes or groups). */
function lintBar(content: string, offset: number, out: Diagnostic[], notes: LintNote[]): number {
  let events = 0
  let repeatStart = false
  let repeatEnd: Token | null = null
  let chord: Token | null = null
  const error = (t: Token, message: string) => out.push({ from: t.from, to: t.to, severity: 'error', message })
  const note = (s: string, from: number, within: Token) => {
    const p = noteProblem(s)
    // an empty note (double space in a group) marks the whole group
    if (p) out.push(s ? { from, to: from + s.length, ...p } : { from: within.from, to: within.to, ...p })
    else {
      const m = s.match(/^\(?\+?(\d+|x)\)?\/\+?(\d+)(\D?)$/)
      if (m) {
        const dead = m[1] === 'x'
        notes.push({ fret: dead ? 0 : Number(m[1]), string: Number(m[2]), technique: m[3], dead, from, to: from + s.length })
      }
    }
  }
  for (const t of tokenize(content, offset)) {
    const tok = t.text
    if (repeatEnd) {
      error(t, `"${tok}" after the end of a repeat`)
    } else if (tok === '|:') {
      if (repeatStart || events > 0 || chord) error(t, '`|:` must start the bar')
      repeatStart = true
    } else if (tok.startsWith(':|x')) {
      if (!UINT.test(tok.slice(3))) error(t, `bad repeat "${tok}" (expected :|x2)`)
      repeatEnd = t
    } else if (tok.startsWith('@')) {
      if (tok.length === 1) error(t, 'empty chord name')
      else if (chord) error(t, `two chord names in a row ("${chord.text}" has no note)`)
      chord = t
    } else if (tok.startsWith('(') && tok.endsWith(')') && tok.includes(' ')) {
      let from = t.from + 1
      for (const n of tok.slice(1, -1).split(' ')) {
        note(n, from, t)
        from += n.length + 1
      }
      events++
      chord = null
    } else {
      note(tok, t.from, t)
      events++
      chord = null
    }
  }
  if (chord) error(chord, 'chord name without a note')
  return events
}

/** Most common value (largest one on ties), or null. */
function mode(values: number[]) {
  const counts = new Map<number, number>()
  for (const v of values) counts.set(v, (counts.get(v) ?? 0) + 1)
  let best: number | null = null
  for (const [v, c] of counts) {
    const bc = best === null ? 0 : counts.get(best)!
    if (c > bc || (c === bc && v > best!)) best = v
  }
  return best
}

export function lintTab(doc: Text): Diagnostic[] {
  const out: Diagnostic[] = []
  const bars: { from: number; to: number; label: string; events: number }[] = []
  const notes: LintNote[] = []
  for (let n = 1; n <= doc.lines; n++) {
    const line = doc.line(n)
    const text = line.text
    const trimmed = text.trim()
    const lead = text.length - text.trimStart().length
    if (trimmed === '' || trimmed.startsWith('==')) continue
    if (!trimmed.startsWith('bar')) {
      out.push({ from: line.from + lead, to: line.to, severity: 'error', message: 'expected `== Section`, `bar N: ...` or a blank line' })
      continue
    }
    const colon = text.indexOf(':', lead + 3)
    if (colon < 0) {
      out.push({ from: line.from + lead, to: line.to, severity: 'error', message: 'expected `bar N: ...`' })
      continue
    }
    const num = text.slice(lead + 3, colon).trim()
    if (!/^[+-]?\d+$/.test(num)) {
      out.push({ from: line.from + lead, to: line.from + colon + 1, severity: 'error', message: `bad bar number "${num}"` })
      continue
    }
    const before = out.length
    const events = lintBar(text.slice(colon + 1), line.from + colon + 1, out, notes)
    if (!out.slice(before).some((d) => d.severity === 'error')) bars.push({ from: line.from + lead, to: line.from + colon + 1, label: `bar ${num}`, events })
  }

  // a technique links a note to the next one on its string: check that one
  const pending = new Map<number, LintNote>()
  const warn = (n: LintNote, message: string) => out.push({ from: n.to - 1, to: n.to, severity: 'warning', message })
  for (const n of notes) {
    const from = pending.get(n.string)
    if (from) {
      const name = TECHNIQUES[from.technique]
      if (n.dead) warn(from, `${name} to a dead note`)
      else if (from.fret === n.fret) warn(from, `${name} to the same fret (${n.fret})`)
      else if (from.technique === 'h' && n.fret < from.fret) warn(from, `hammer-on down to fret ${n.fret}: a pull-off (p)?`)
      else if (from.technique === 'p' && n.fret > from.fret) warn(from, `pull-off up to fret ${n.fret}: a hammer-on (h)?`)
    }
    if (n.technique) pending.set(n.string, n)
    else pending.delete(n.string)
  }
  for (const n of pending.values()) warn(n, `${TECHNIQUES[n.technique]} to nothing: no later note on string ${n.string}`)

  // bars with far fewer or more notes than most bars of the song
  const usual = mode(bars.map((b) => b.events))
  if (usual !== null && usual > 0) {
    const low = Math.ceil(usual * 0.6)
    const high = usual + Math.max(2, Math.round(usual * 0.25))
    for (const b of bars) {
      if (b.events === 0) out.push({ from: b.from, to: b.to, severity: 'warning', message: `${b.label} is empty` })
      else if (b.events < low || b.events > high)
        out.push({
          from: b.from,
          to: b.to,
          severity: 'warning',
          message: `${b.label} has ${b.events} note${b.events === 1 ? '' : 's'}, most bars have ${usual}: missed or misread notes?`,
        })
    }
  }
  return out
}

// --- completion: chord names already used in the song --------------------------------

export function chordCompletions(context: CompletionContext): CompletionResult | null {
  const word = context.matchBefore(/@[^\s()]*/)
  if (!word) return null
  const counts = new Map<string, number>()
  const re = /@([^\s()]+)/g
  const text = context.state.doc.toString()
  for (let m: RegExpExecArray | null; (m = re.exec(text)); ) {
    if (m.index === word.from) continue // the one being typed
    counts.set(m[1], (counts.get(m[1]) ?? 0) + 1)
  }
  if (counts.size === 0) return null
  const options: Completion[] = [...counts].map(([name, n]) => ({
    label: `@${name}`,
    type: 'constant',
    detail: `×${n}`,
    boost: Math.min(n, 99) / 100,
  }))
  return { from: word.from, options, validFor: /^@[^\s()]*$/ }
}
