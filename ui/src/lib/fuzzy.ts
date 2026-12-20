// Fuzzy matching for the command palette: every word typed has to appear in the text, whole
// or as runs of letters starting words ("nem" and "noelma" find "Nothing Else Matters", but
// "flower" doesn't find "from a YouTube link"). Ignores case and accents. Higher scores for
// whole substrings, word starts and longer runs.

export const fold = (s: string) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()

export type Match = { score: number; /** matched character indices in the text */ positions: number[] }

const boundary = (s: string, i: number) => i === 0 || !/[a-z0-9]/.test(s[i - 1])

function matchWord(word: string, text: string): Match | null {
  // a substring, best at a word start
  let best: Match | null = null
  for (let i = text.indexOf(word); i >= 0; i = text.indexOf(word, i + 1)) {
    const score = 100 + word.length * 10 + (boundary(text, i) ? 50 : 0) - i * 0.1
    if (!best || score > best.score) best = { score, positions: Array.from(word, (_, k) => i + k) }
    if (boundary(text, i)) break
  }
  return best ?? subsequence(word, text, false) ?? subsequence(word, text, true)
}

/**
 * Each letter right after the previous one or at a word start: preferably the former or, if
 * `jump`, the latter.
 */
function subsequence(word: string, text: string, jump: boolean): Match | null {
  const positions: number[] = []
  let score = 0
  let from = 0
  for (const c of word) {
    const prev = positions[positions.length - 1]
    const next = text.indexOf(c, from)
    if (next < 0) return null
    const run = prev != null && next === prev + 1
    let start = -1
    for (let j = next; j >= 0 && start < 0; j = text.indexOf(c, j + 1)) if (boundary(text, j)) start = j
    const i = jump ? (start >= 0 ? start : run ? next : -1) : run ? next : start
    if (i < 0) return null
    score += 10 + (boundary(text, i) ? 8 : 0) + (prev != null && i === prev + 1 ? 6 : 0) - (prev != null ? Math.min(i - prev - 1, 10) * 0.5 : 0)
    positions.push(i)
    from = i + 1
  }
  return { score, positions }
}

/** How well `query` matches `text` (null: it doesn't). An empty query matches everything. */
export function fuzzyMatch(query: string, text: string): Match | null {
  const words = fold(query).split(/\s+/).filter(Boolean)
  const hay = fold(text)
  let score = -hay.length * 0.05 // shorter texts first
  const positions: number[] = []
  for (const w of words) {
    const m = matchWord(w, hay)
    if (!m) return null
    score += m.score
    positions.push(...m.positions)
  }
  return { score, positions }
}

/** `text` split into runs, `hit` where it matched (for highlighting). */
export function highlight(text: string, positions: number[]): { text: string; hit: boolean }[] {
  const hits = new Set(positions)
  const out: { text: string; hit: boolean }[] = []
  for (let i = 0; i < text.length; i++) {
    const hit = hits.has(i)
    const last = out[out.length - 1]
    if (last && last.hit === hit) last.text += text[i]
    else out.push({ text: text[i], hit })
  }
  return out
}
