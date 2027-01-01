// The embedded YouTube player, driven through the iframe API's postMessage protocol (no
// script to load): `seek()` commands, and the current time from its `infoDelivery`
// messages (sent after we say we're `listening`), interpolated between messages.

import { untrack } from 'svelte'
import type { BarTiming } from './api'

/**
 * Seconds the highlights (bar, slot, fretboard, page) are shown ahead of the video's time:
 * better a hair early than late (the screen and the paint come after the time is read).
 */
export const VISUAL_LEAD = 0.03
/** A report this far behind our interpolated time is a jump back (seek in the iframe), not jitter. */
const BACK_JUMP = 0.5

/** A range of the video played over and over (`from`..`to`: the bars it covers). */
export type Loop = { start: number; end: number; from: number; to: number }

export class YouTubePlayer {
  /** Seconds, updated ~10 times a second while playing. */
  time = $state(0)
  playing = $state(false)
  /** Playback rate (1 = normal speed). */
  rate = $state(1)
  loop = $state<Loop | null>(null)

  #iframe: HTMLIFrameElement | null = null
  #reported = { time: 0, at: 0, rate: 1 }
  #heard = false
  #pendingRate: number | null = null // asked for, not reported back yet
  #floor = 0 // latest time handed out by now(): it doesn't go back on a late report
  #looped = 0 // when we last jumped back to the loop start

  /** Svelte attachment for the player's iframe (`{@attach player.attach}`). */
  attach = (iframe: HTMLIFrameElement) => {
    this.#iframe = iframe
    this.#heard = false
    const listen = () => {
      if (!this.#heard) this.#post({ event: 'listening', id: 1, channel: 'widget' })
    }
    const onMessage = (e: MessageEvent) => {
      if (e.source !== iframe.contentWindow || typeof e.data !== 'string') return
      let msg: { event?: string; info?: { currentTime?: number; currentTimeLastUpdated_?: number; playerState?: number; playbackRate?: number } }
      try {
        msg = JSON.parse(e.data)
      } catch {
        return
      }
      if (!this.#heard) {
        this.#heard = true
        // a new iframe (e.g. after switching views) starts at normal speed
        if (this.rate !== 1) this.setRate(this.rate)
      }
      const info = msg.info
      if (!info) return
      if (typeof info.playbackRate === 'number') {
        this.#reported.rate = info.playbackRate
        if (this.#pendingRate === null) this.rate = info.playbackRate
        else if (this.#pendingRate === info.playbackRate) this.#pendingRate = null
      }
      if (typeof info.playerState === 'number') {
        this.#reported = { ...this.#reported, time: this.#now(), at: performance.now() }
        this.playing = info.playerState === 1
      }
      if (typeof info.currentTime === 'number') {
        // the time was read when the player says (wall clock), not when the message got
        // through: a busy page handles it late, and the time would be shown late
        const stamp = info.currentTimeLastUpdated_
        const age = typeof stamp === 'number' ? Math.max(0, Math.min(1000, Date.now() - stamp * 1000)) : 0
        this.#reported = { ...this.#reported, time: info.currentTime, at: performance.now() - age }
        this.time = this.now()
      }
    }
    window.addEventListener('message', onMessage)
    iframe.addEventListener('load', listen)
    // the player may not be ready at `load`: keep asking until it answers
    const retry = setInterval(listen, 1000)
    const tick = setInterval(() => {
      if (this.playing) this.time = this.now()
      this.#checkLoop()
    }, 100)
    return () => {
      window.removeEventListener('message', onMessage)
      iframe.removeEventListener('load', listen)
      clearInterval(retry)
      clearInterval(tick)
      if (this.#iframe === iframe) this.#iframe = null
    }
  }

  #now() {
    const r = this.#reported
    return this.playing ? r.time + ((performance.now() - r.at) / 1000) * r.rate : r.time
  }

  /**
   * The current time, interpolated between the player's reports (cheap: for animation
   * frames). While playing it never steps back a little: a report a bit behind the
   * interpolation would move highlights back and forth; it holds until the time catches up.
   * Seeks, loops and big jumps do go back.
   */
  now() {
    const t = this.#now()
    if (this.playing && t < this.#floor && this.#floor - t < BACK_JUMP) return this.#floor
    return (this.#floor = t)
  }

  /** The time highlights show: `now()`, a little ahead while playing (`VISUAL_LEAD`). */
  shown() {
    return this.playing ? this.now() + VISUAL_LEAD * this.rate : this.now()
  }

  #checkLoop() {
    const l = this.loop
    // (stale time reports can arrive right after a seek: give it a moment)
    if (!l || !this.playing || performance.now() - this.#looped < 500) return
    if (this.time >= l.end) {
      this.#looped = performance.now()
      this.#seek(l.start)
    }
  }

  #post(msg: unknown) {
    this.#iframe?.contentWindow?.postMessage(JSON.stringify(msg), '*')
  }

  #command(func: string, args: unknown[] = []) {
    this.#post({ event: 'command', func, args, id: 1, channel: 'widget' })
  }

  /** Play from `t` seconds (stops looping if that's outside the loop). */
  seek(t: number) {
    if (this.loop && (t < this.loop.start || t >= this.loop.end)) this.loop = null
    this.#seek(t)
  }

  #seek(t: number) {
    this.#command('seekTo', [t, true])
    this.#command('playVideo')
    this.time = t
    this.#floor = t
    this.#reported = { ...this.#reported, time: t, at: performance.now() }
  }

  /** Whether its iframe is shown (it can play). */
  get attached() {
    return this.#iframe != null
  }

  play() {
    if (!this.playing) this.togglePlay()
  }

  /** 0 to 100. */
  setVolume(volume: number) {
    this.#command('setVolume', [volume])
  }

  pause() {
    if (this.playing) this.togglePlay()
  }

  /** Pause, or play from where it is. */
  togglePlay() {
    this.#reported = { ...this.#reported, time: this.#now(), at: performance.now() }
    this.playing = !this.playing
    this.#command(this.playing ? 'playVideo' : 'pauseVideo')
  }

  /** Change the playback speed (YouTube supports 0.25 to 2). */
  setRate(rate: number) {
    this.#reported = { ...this.#reported, time: this.#now(), at: performance.now(), rate }
    this.#pendingRate = rate
    this.rate = rate
    this.#command('setPlaybackRate', [rate])
  }

  /** Play `loop` over and over from its start, or stop looping (null). */
  setLoop(loop: Loop | null) {
    this.loop = loop
    if (loop) {
      this.#looped = performance.now()
      this.#seek(loop.start)
    }
  }
}

/**
 * `f` of the video's time, kept current on animation frames while it plays (from `shown()`,
 * not the ~10/s `time`), and only changing when its value does (`same`): for highlights.
 * Call it while a component is created (`of`: the player, read in an effect).
 */
export function atVideo<T>(of: () => YouTubePlayer, f: (t: number) => T, same: (a: T, b: T) => boolean = Object.is): { readonly current: T } {
  let value = $state.raw<T>(untrack(() => f(of().shown())))
  const set = (v: T) => {
    if (!same(v, value)) value = v
  }
  $effect(() => {
    const player = of()
    // tracked: what `f` depends on, whether it plays, and the time while paused (seeks)
    const v = f(player.playing ? player.shown() : player.time)
    untrack(() => set(v))
    if (!player.playing) return
    let raf = 0
    const tick = () => {
      set(f(player.shown()))
      raf = requestAnimationFrame(tick)
    }
    raf = requestAnimationFrame(tick)
    return () => cancelAnimationFrame(raf)
  })
  return {
    get current() {
      return value
    },
  }
}

export const embedUrl = (id: string) =>
  `https://www.youtube-nocookie.com/embed/${id}?enablejsapi=1&rel=0&modestbranding=1&origin=${encodeURIComponent(location.origin)}`

/** The bar being played at `t` (the latest playing that contains it), if any. */
export function barAt(timings: BarTiming[], t: number): number | null {
  return timingAt(timings, t)?.bar ?? null
}

/** The bar playing at `t` (the latest one that contains it), if any. */
export function timingAt(timings: BarTiming[], t: number): BarTiming | null {
  let hit: BarTiming | null = null
  for (const b of timings) {
    if (b.start > t) break
    if (t < b.end) hit = b
  }
  return hit
}

// per-note times are used when they match the bar's slots in the current text (it may
// have been edited since), else the slots are spread evenly over the bar
const noteTimes = (timing: BarTiming, count: number) => (timing.notes?.length === count ? timing.notes : null)

/** Index of the slot (of `count` in the bar) played at `t` during the bar playing `timing`. */
export function slotAt(timing: BarTiming, count: number, t: number): number {
  if (count <= 1) return 0
  const notes = noteTimes(timing, count)
  if (notes) {
    let i = 0
    while (i + 1 < count && notes[i + 1] <= t) i++
    return i
  }
  const f = (t - timing.start) / Math.max(1e-3, timing.end - timing.start)
  return Math.min(count - 1, Math.max(0, Math.floor(f * count)))
}

/** When slot `i` (of `count` in the bar) starts during the bar playing `timing`. */
export function slotStart(timing: BarTiming, count: number, i: number): number {
  const notes = noteTimes(timing, count)
  if (notes) return notes[Math.max(0, Math.min(count - 1, i))]
  return timing.start + ((timing.end - timing.start) * Math.max(0, Math.min(count, i))) / Math.max(1, count)
}

/** When a bar is first played, if known. */
export const barStart = (timings: BarTiming[], bar: number): number | null =>
  timings.find((b) => b.bar === bar)?.start ?? null
