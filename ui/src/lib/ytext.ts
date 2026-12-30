// YouTube texts (descriptions, comments): untrusted, shown as text with their links and
// timestamps made clickable, never as HTML.

export type Part = { text: string; url?: string; seek?: number }

const TOKEN = /(https?:\/\/[^\s<>"]+)|((?<![\d:])(?:\d{1,2}:)?\d{1,2}:[0-5]\d(?![\d:]))/g

/** Seconds of a `m:ss` / `h:mm:ss` timestamp. */
export const seconds = (t: string) => t.split(':').reduce((acc, n) => acc * 60 + Number(n), 0)

/** Split `text` into plain runs, http(s) links and timestamps (up to `duration` seconds). */
export function parts(text: string, duration = Infinity): Part[] {
  const out: Part[] = []
  let last = 0
  const plain = (to: number) => {
    if (to > last) out.push({ text: text.slice(last, to) })
  }
  for (const m of text.matchAll(TOKEN)) {
    let tok = m[0]
    const at = m.index
    if (m[1]) {
      // punctuation right after a link isn't part of it (a closing bracket only when unopened)
      tok = tok.replace(/[.,;:!?'*]+$/, '')
      if (tok.endsWith(')') && !tok.includes('(')) tok = tok.slice(0, -1).replace(/[.,;:!?'*]+$/, '')
      plain(at)
      out.push({ text: tok, url: tok })
      last = at + tok.length
    } else {
      const t = seconds(tok)
      if (t > duration + 1) continue
      plain(at)
      out.push({ text: tok, seek: t })
      last = at + tok.length
    }
  }
  plain(text.length)
  return out
}

const relative = new Intl.RelativeTimeFormat(undefined, { numeric: 'auto' })
const UNITS: [Intl.RelativeTimeFormatUnit, number][] = [
  ['year', 365 * 86400],
  ['month', 30 * 86400],
  ['week', 7 * 86400],
  ['day', 86400],
  ['hour', 3600],
  ['minute', 60],
]

/** "3 weeks ago" for Unix seconds `t`. */
export function ago(t: number, now = Date.now() / 1000): string {
  const d = now - t
  for (const [unit, s] of UNITS) if (d >= s) return relative.format(-Math.floor(d / s), unit)
  return relative.format(0, 'second')
}
