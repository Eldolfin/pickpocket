// Line diff (longest common subsequence), enough for tab texts of a few hundred lines.

export type DiffLine = { op: ' ' | '-' | '+'; text: string; a?: number; b?: number } // a, b: 1-based line numbers

export function diffLines(before: string, after: string): DiffLine[] {
  const a = before.replace(/\n$/, '').split('\n')
  const b = after.replace(/\n$/, '').split('\n')
  if (before === '') a.length = 0
  if (after === '') b.length = 0
  // common prefix / suffix outside the quadratic part
  let start = 0
  while (start < a.length && start < b.length && a[start] === b[start]) start++
  let endA = a.length
  let endB = b.length
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) endA--, endB--
  const n = endA - start
  const m = endB - start
  // lcs[i][j]: LCS length of a[start+i..endA] and b[start+j..endB]
  const lcs = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1))
  for (let i = n - 1; i >= 0; i--)
    for (let j = m - 1; j >= 0; j--)
      lcs[i][j] = a[start + i] === b[start + j] ? lcs[i + 1][j + 1] + 1 : Math.max(lcs[i + 1][j], lcs[i][j + 1])

  const out: DiffLine[] = []
  for (let k = 0; k < start; k++) out.push({ op: ' ', text: a[k], a: k + 1, b: k + 1 })
  let i = 0
  let j = 0
  while (i < n || j < m) {
    if (i < n && j < m && a[start + i] === b[start + j]) {
      out.push({ op: ' ', text: a[start + i], a: start + i + 1, b: start + j + 1 })
      i++, j++
    } else if (i < n && (j === m || lcs[i + 1][j] >= lcs[i][j + 1])) {
      out.push({ op: '-', text: a[start + i], a: start + i + 1 })
      i++
    } else {
      out.push({ op: '+', text: b[start + j], b: start + j + 1 })
      j++
    }
  }
  for (let k = 0; k < a.length - endA; k++) out.push({ op: ' ', text: a[endA + k], a: endA + k + 1, b: endB + k + 1 })
  return out
}

/** Changed lines with `context` unchanged lines around them; `null` marks skipped runs. */
export function hunks(lines: DiffLine[], context = 3): (DiffLine | null)[] {
  const keep = lines.map(() => false)
  lines.forEach((l, k) => {
    if (l.op === ' ') return
    for (let c = Math.max(0, k - context); c <= Math.min(lines.length - 1, k + context); c++) keep[c] = true
  })
  const out: (DiffLine | null)[] = []
  lines.forEach((l, k) => {
    if (keep[k]) out.push(l)
    else if (out.length === 0 || out[out.length - 1] !== null) out.push(null)
  })
  return out
}
