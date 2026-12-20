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
  const bar = barAt(timings, player.time)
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
