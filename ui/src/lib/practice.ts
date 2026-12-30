// Practice mode: loop a range of bars of the video, at reduced speed. Plain functions on a
// player so other controls (buttons, keyboard shortcuts) can share them.

import type { BarTiming } from './api'
import { barAt, type Loop, type YouTubePlayer } from './player.svelte'

/** The playback speeds offered, slowest first. */
export const SPEEDS = [0.5, 0.75, 1]

export const speedLabel = (rate: number) => `${rate}×`

export function setSpeed(player: YouTubePlayer, rate: number) {
  if (rate !== player.rate) player.setRate(rate)
}

/** One step slower in `SPEEDS` (stays at the slowest). */
export function slower(player: YouTubePlayer) {
  const below = SPEEDS.filter((s) => s < player.rate)
  setSpeed(player, below.length ? below[below.length - 1] : SPEEDS[0])
}

/** One step faster in `SPEEDS` (stays at the fastest). */
export function faster(player: YouTubePlayer) {
  setSpeed(player, SPEEDS.find((s) => s > player.rate) ?? SPEEDS[SPEEDS.length - 1])
}

/**
 * The video range playing bars `a` to `b` once (either order): from the first playing of
 * the lower bar to the end of the first playing of the higher one after it. Null if the
 * bars have no timings.
 */
export function loopRange(timings: BarTiming[], a: number, b: number): Loop | null {
  const from = Math.min(a, b)
  const to = Math.max(a, b)
  const i = timings.findIndex((t) => t.bar === from)
  if (i < 0) return null
  const start = timings[i].start
  let end = timings.slice(i).find((t) => t.bar === to)?.end
  if (end == null) {
    // the end bar has no timing of its own: go on while the bars stay in the range
    end = start
    for (const t of timings.slice(i)) {
      if (t.bar < from || t.bar > to) break
      end = Math.max(end, t.end)
    }
  }
  return end > start ? { start, end, from, to } : null
}

/** Loop bars `a` to `b` (and play from the start of the loop). False if they have no timings. */
export function loopBars(player: YouTubePlayer, timings: BarTiming[], a: number, b: number = a): boolean {
  const loop = loopRange(timings, a, b)
  if (loop) player.setLoop(loop)
  return loop != null
}

/** Loop the bar being played. False if there isn't one. */
export function loopCurrentBar(player: YouTubePlayer, timings: BarTiming[]): boolean {
  const bar = barAt(timings, player.now())
  return bar != null && loopBars(player, timings, bar)
}

export function clearLoop(player: YouTubePlayer) {
  player.setLoop(null)
}

/** Loop the bar being played, or stop looping if already looping. */
export function toggleLoop(player: YouTubePlayer, timings: BarTiming[]): boolean {
  if (player.loop) {
    clearLoop(player)
    return false
  }
  return loopCurrentBar(player, timings)
}

/** Whether `bar` is in the loop. */
export const inLoop = (player: YouTubePlayer, bar: number) =>
  player.loop != null && bar >= player.loop.from && bar <= player.loop.to

/**
 * Which section each bar of the tab text is in (`== Name` headings). Without headings, the
 * tab lines (bars between blank lines) stand in for sections.
 */
export function barSections(text: string): Map<number, number> {
  const lines = text.split('\n')
  const headings = lines.some((l) => /^==/.test(l))
  const out = new Map<number, number>()
  let section = 0
  let fresh = true // nothing in the current section yet
  for (const line of lines) {
    const b = line.match(/^bar\s+(\d+):/)
    if (b) {
      out.set(Number(b[1]), section)
      fresh = false
    } else if ((headings ? /^==/.test(line) : !line.trim()) && !fresh) {
      section++
      fresh = true
    }
  }
  return out
}

/** When each playing of a section starts in the video (a repeated section starts again). */
export function sectionStarts(text: string, timings: BarTiming[]): number[] {
  const sections = barSections(text)
  const out: number[] = []
  let prev: number | undefined
  for (const t of timings) {
    const s = sections.get(t.bar)
    if (s === undefined) continue
    if (s !== prev) out.push(t.start)
    prev = s
  }
  return out
}

/** Play from the start of the next section. False if there's none. */
export function nextSection(player: YouTubePlayer, starts: number[]): boolean {
  const t = starts.find((s) => s > player.time + 0.25)
  if (t !== undefined) player.seek(t)
  return t !== undefined
}

/**
 * Play from the start of the section being played or, right after its start (like a
 * "previous track" button), of the one before. False if there's none.
 */
export function previousSection(player: YouTubePlayer, starts: number[]): boolean {
  const before = starts.filter((s) => s < player.time - 1.5)
  const t = before.length ? before[before.length - 1] : starts[0]
  if (t !== undefined) player.seek(t)
  return t !== undefined
}

/**
 * The name of each section of `barSections` (its `== Name` heading, else "Section N" or,
 * without headings, "Line N").
 */
export function sectionNames(text: string): string[] {
  const lines = text.split('\n')
  const headings = lines.some((l) => /^==/.test(l))
  const names: string[] = []
  let section = 0
  let fresh = true
  let heading: string | null = null
  for (const line of lines) {
    const h = line.match(/^==\s*(.*)$/)
    if (/^bar\s+\d+:/.test(line)) {
      if (fresh) names[section] = heading || `${headings ? 'Section' : 'Line'} ${section + 1}`
      heading = null
      fresh = false
    } else if ((headings ? h : !line.trim()) && !fresh) {
      section++
      fresh = true
    }
    if (h) heading = h[1].trim()
  }
  return names
}

/** Each playing of a section in the video: its name, first bar, start, and which playing it is (1, 2…). */
export function sectionPlayings(text: string, timings: BarTiming[]) {
  const sections = barSections(text)
  const names = sectionNames(text)
  const seen = new Map<number, number>()
  const out: { name: string; bar: number; start: number; time: number }[] = []
  let prev: number | undefined
  for (const t of timings) {
    const s = sections.get(t.bar)
    if (s === undefined) continue
    if (s !== prev) {
      const n = (seen.get(s) ?? 0) + 1
      seen.set(s, n)
      out.push({ name: names[s] ?? `Section ${s + 1}`, bar: t.bar, start: t.start, time: n })
    }
    prev = s
  }
  return out
}
