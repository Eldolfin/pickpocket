// Tab playback: a look-ahead scheduler of plucked notes (the guitar sound: sound.svelte.ts)
// on the Web Audio clock. Every slot is an eighth note.
//
// Linked to the song's video (`follow`), the synth and the video never play at once:
// starting one stops the other. A debug option (`withVideo`, in the command palette) locks
// the synth to the video's clock instead: each slot is played at its time in the video (bar
// and note timings), so pausing, seeking, looping or slowing down the video does the same
// to the synth.

import { untrack } from 'svelte'
import type { BarTiming } from './api'
import { slotStart, type YouTubePlayer } from './player.svelte'
import { sound } from './sound.svelte'
import { parseTab, type Score, type Slot } from './tab'

const TUNING = [64, 59, 55, 50, 45, 40] // MIDI notes of strings 1 (high e) .. 6 (low E)
const LOOKAHEAD = 0.15 // seconds scheduled ahead of the audio clock
const TICK = 25 // ms between scheduler runs
const JUMP = 0.3 // s: the video this far from the synth's clock was moved (seek, loop, stall)
const NUDGE = 0.03 // share of the clock error corrected each tick (smooths the player's reports)
const WITH_VIDEO_KEY = 'vtt.debug.synthWithVideo'

// ---------------------------------------------------------------- player

/** A slot to sound at `time` (audio clock), `step` seconds long; `index`: its position in score.order. */
type Due = { slot: Slot; time: number; index: number; step: number }
/** A slot at its time `t` in the video, `step` video seconds long. */
type Cue = { t: number; step: number; slot: Slot; index: number }

class Player {
  playing = $state(false)
  bpm = $state(90) // quarter notes per minute
  position = $state(0) // index in score.order of the current (or next) slot
  score = $state.raw<Score>({ bars: [], order: [] })
  /** The slot under the cursor (null when stopped at the start). */
  current = $derived<Slot | null>(this.playing || this.position > 0 ? (this.score.order[this.position] ?? null) : null)
  /** Following the video's clock: sounds whenever the video plays, until stopped. */
  locked = $state(false)
  /** Synth loudness (1 = normal). */
  volume = $state(1)
  /** Seconds the synth is moved against the video when locked to it (debug). */
  offset = $state(0)
  /** Debug: play along with the video, locked to its clock (else they never play at once). */
  withVideo = $state(localStorage.getItem(WITH_VIDEO_KEY) === '1')

  setWithVideo(on: boolean) {
    this.withVideo = on
    if (on) localStorage.setItem(WITH_VIDEO_KEY, '1')
    else localStorage.removeItem(WITH_VIDEO_KEY)
    if (!on && this.locked) this.stop()
  }

  /** Without the video, play the notes at their times in it (the teleprompter). */
  timed = $state(false)
  /** Playback speed when `timed`. */
  speed = $state(1)

  private ctx: AudioContext | null = null
  private master: GainNode | null = null
  private out: AudioNode | null = null
  private end: number | null = null // stop before this slot (playing one bar), null: to the end
  private next = 0 // next slot to schedule
  private nextTime = 0 // when the slot being scheduled sounds
  private freeTime = 0 // when the next slot sounds, playing on our own
  private queue: { time: number; index: number }[] = []
  private ringing: (AudioBufferSourceNode | null)[] = [null, null, null, null, null, null] // per string
  private gains: (GainNode | null)[] = [null, null, null, null, null, null]
  private base = [0, 0, 0, 0, 0, 0] // MIDI note each ringing source was plucked at
  private rate = [1, 1, 1, 1, 1, 1] // its playback rate (moved by slides, hammer-ons, pull-offs)
  private timer: ReturnType<typeof setInterval> | null = null
  private raf = 0
  private dest: AudioNode | null = null
  private bus: GainNode | null = null // notes go through it, dropped to silence them all at once
  private startedAt = 0

  // the video it follows
  private video: YouTubePlayer | null = null
  private timings: BarTiming[] = []
  private cues: Cue[] = []
  private cuesOf: { score: Score; timings: BarTiming[] } | null = null
  private cuesUsed: Cue[] | null = null
  private cue = 0 // next cue to schedule
  private lastT = 0 // video time of the last cue scheduled
  /** Video time `v` at audio time `a`, the video playing at `rate`. */
  private clock: { a: number; v: number; rate: number } | null = null

  /**
   * Follow this video and its bar timings (from the song page, which has both). Returns the
   * function unlinking it. While linked, the video starting pauses the synth when it plays on
   * its own (no timings for where it is).
   */
  follow(video: YouTubePlayer, timings: BarTiming[]): () => void {
    untrack(() => {
      if (this.locked && this.video !== video) this.halt()
      this.video = video
      this.timings = timings
    })
    const unwatch = $effect.root(() => {
      $effect(() => {
        if (!video.playing) return
        untrack(() => {
          // (a report from before our own pause can arrive right after starting)
          if (this.playing && !this.locked && performance.now() - this.startedAt > 400) this.pause()
        })
      })
    })
    return () => {
      unwatch()
      if (this.video !== video) return
      if (this.locked) this.halt()
      this.video = null
      this.timings = []
    }
  }

  load(text: string) {
    // untracked: called from an $effect, which must only depend on `text`. Reading
    // `position`/`score` here made every cursor move re-parse the tab and re-render it,
    // in a self-invalidating loop (seconds-long frames while playing).
    untrack(() => {
      this.score = parseTab(text)
      if (this.position >= this.score.order.length) this.position = 0
      if (this.next > this.score.order.length) this.next = this.score.order.length
    })
  }

  setVolume(volume: number) {
    this.volume = volume
    if (this.master) this.master.gain.value = volume
  }

  setOffset(seconds: number) {
    this.offset = seconds
    this.clock = null // lock again
  }

  private audio() {
    if (!this.ctx) {
      const ctx = new AudioContext()
      this.ctx = ctx
      this.master = ctx.createGain()
      this.master.gain.value = this.volume
      this.master.connect(sound.output(ctx))
      this.dest = this.master
      this.cut()
    }
    return this.ctx
  }

  /** Play from the cursor: along with the video if it can, else on its own (pausing the video). */
  async play() {
    if (this.playing || this.score.order.length === 0) return
    this.end = null
    if (this.timed && this.getCues().length) {
      if (this.locked) this.halt()
      this.video?.pause()
      await this.start()
      return
    }
    const v = this.syncable()
    // armed: carry on with the video; else from the slot under the cursor, or the video's time
    const t = v && (this.locked ? v.now() : this.position > 0 ? this.timeOf(this.position) : v.now())
    if (v && t != null) {
      if (!this.locked) await this.start(true)
      if (Math.abs(t - v.now()) > 0.25) v.seek(t)
      else v.play()
      return
    }
    if (this.locked) this.halt()
    this.video?.pause()
    await this.start()
  }

  /** The linked video, if the synth plays along (debug option on, shown, the tab has bar timings). */
  private syncable(): YouTubePlayer | null {
    const v = this.video
    return v && this.withVideo && v.attached && this.getCues().length ? v : null
  }

  /** The video time of position `index` of score.order, if its bar has timings. */
  private timeOf(index: number): number | null {
    return this.getCues().find((c) => c.index === index)?.t ?? null
  }

  /** The slots of the tab at their video times (cached for the score and timings). */
  private getCues(): Cue[] {
    const { score, timings } = this
    if (this.cuesOf?.score === score && this.cuesOf.timings === timings) return this.cues
    const byNumber = new Map<number, Score['bars'][number]>()
    for (const b of score.bars) if (!byNumber.has(b.number)) byNumber.set(b.number, b)
    const at = new Map<Slot, number[]>() // positions of each slot in the playing order
    score.order.forEach((s, i) => {
      const list = at.get(s)
      if (list) list.push(i)
      else at.set(s, [i])
    })
    const playings = new Map<number, number>() // bar number -> playings seen so far
    const cues: Cue[] = []
    for (const timing of timings) {
      const bar = byNumber.get(timing.bar)
      if (!bar || !bar.slots.length) continue
      const k = playings.get(timing.bar) ?? 0
      playings.set(timing.bar, k + 1)
      const n = bar.slots.length
      for (let i = 0; i < n; i++) {
        const t = slotStart(timing, n, i)
        const end = i + 1 < n ? slotStart(timing, n, i + 1) : timing.end
        const pos = at.get(bar.slots[i]) ?? []
        cues.push({ t, step: Math.max(0.02, end - t), slot: bar.slots[i], index: pos[k] ?? pos[0] ?? -1 })
      }
    }
    cues.sort((a, b) => a.t - b.t)
    this.cues = cues
    this.cuesOf = { score, timings }
    return cues
  }

  /** Bar index (in score.bars) being played on its own by `playBar`, or null. */
  get soloBar(): number | null {
    return this.playing && this.end != null ? (this.score.order[this.position]?.bar ?? null) : null
  }

  /** Play one bar (index in score.bars) once, from its first playing, then stop. */
  async playBar(bar: number) {
    const from = this.barPosition(bar)
    if (from < 0) return
    this.halt()
    this.video?.pause() // on its own, at its own tempo
    this.position = from
    this.end = from + this.score.bars[bar].slots.length
    await this.start()
  }

  /** Start scheduling: on our own clock, or `locked` to the video's (sounding while it plays). */
  private async start(locked = false) {
    const ctx = this.audio()
    if (ctx.state === 'suspended') await ctx.resume()
    if (this.position >= this.score.order.length) this.position = 0
    this.locked = locked
    this.playing = !locked
    this.startedAt = performance.now()
    this.next = this.position
    this.freeTime = ctx.currentTime + 0.05
    this.queue = []
    this.clock = null
    if (!locked && this.timed && this.end == null) this.startTimed(ctx)
    if (this.timer) clearInterval(this.timer)
    this.schedule()
    this.timer = setInterval(() => this.schedule(), TICK)
    if (this.playing) this.animate()
  }

  /** Start the video's timing on the synth's own clock, from the slot under the cursor. */
  private startTimed(ctx: AudioContext) {
    const cues = this.getCues()
    if (!cues.length) return
    // from the start: like the video, including what comes before the first note
    const from = this.position === 0 ? 0 : cues.findIndex((c) => c.index >= this.position)
    this.cue = Math.max(0, from)
    this.cuesUsed = cues
    this.clock = { a: ctx.currentTime + 0.05, v: cues[this.cue].t, rate: this.speed }
  }

  setSpeed(speed: number) {
    this.speed = speed
    if (this.playing && this.clock && !this.locked) this.seek(this.position)
  }

  /** Move the cursor along with the sound, on animation frames while playing. */
  private animate() {
    if (this.raf) return
    const frame = () => {
      this.cursor()
      this.raf = this.playing ? requestAnimationFrame(frame) : 0
    }
    this.raf = requestAnimationFrame(frame)
  }

  pause() {
    if (this.locked) {
      // the synth goes quiet with the video, and comes back with it
      this.video?.pause()
      this.silence()
      return
    }
    if (!this.playing) return
    this.halt() // resumes from the slot under the cursor
  }

  stop() {
    if (this.locked) this.video?.pause()
    this.halt()
    this.position = 0
  }

  toggle() {
    if (this.playing) this.pause()
    else this.play()
  }

  /** Move the cursor to a slot (keeps playing from there if playing). */
  seek(index: number) {
    const was = this.playing
    this.halt()
    this.position = Math.max(0, Math.min(index, this.score.order.length - 1))
    if (was) this.play()
  }

  /** First position in the playing order of a bar. */
  barPosition(bar: number) {
    return this.score.order.findIndex((s) => s.bar === bar)
  }

  private halt(damp = true) {
    this.playing = false
    this.locked = false
    this.clock = null
    if (this.timer) clearInterval(this.timer)
    this.timer = null
    cancelAnimationFrame(this.raf)
    this.raf = 0
    this.queue = []
    if (damp) this.cut()
  }

  /** Stop sounding (armed: until the video plays again). */
  private silence() {
    if (this.playing) this.cut()
    this.playing = false
    this.queue = []
    this.clock = null
  }

  /** Silence every note, ringing or scheduled, by dropping the bus they go through. */
  private cut() {
    const ctx = this.ctx
    if (!ctx || !this.dest) return
    const old = this.bus
    if (old) {
      old.gain.setTargetAtTime(0, ctx.currentTime, 0.015)
      setTimeout(() => old.disconnect(), 200)
    }
    this.bus = ctx.createGain()
    this.bus.connect(this.dest)
    this.out = this.bus
    this.ringing.fill(null)
    this.gains.fill(null)
  }

  private damp(string: number, at: number) {
    const g = this.gains[string]
    const src = this.ringing[string]
    if (g && src) {
      g.gain.cancelScheduledValues(at)
      g.gain.setValueAtTime(g.gain.value, at)
      g.gain.setTargetAtTime(0, at, 0.015)
      try {
        src.stop(at + 0.1)
      } catch {}
    }
    this.ringing[string] = null
    this.gains[string] = null
  }

  private schedule() {
    const ctx = this.ctx
    if (!ctx || !this.out) return
    if (this.locked && !this.lock(ctx)) return
    for (let due = this.due(ctx); due; due = this.due(ctx)) {
      const { slot, step } = due
      this.nextTime = due.time
      for (const n of slot.notes) {
        if (n.tied) continue // still ringing from before
        const s = n.string - 1
        if (n.dead) {
          // a muted click, and the string stops ringing
          this.damp(s, this.nextTime)
          const src = ctx.createBufferSource()
          src.buffer = sound.pluck(ctx, TUNING[s], true)
          const g = ctx.createGain()
          g.gain.value = 0.4
          src.connect(g).connect(this.out)
          src.start(this.nextTime)
          continue
        }
        if (n.into && this.ringing[s] && this.link(s, n.into, TUNING[s] + n.fret, step)) continue
        this.damp(s, this.nextTime)
        const src = ctx.createBufferSource()
        src.buffer = sound.pluck(ctx, TUNING[s] + n.fret)
        const g = ctx.createGain()
        g.gain.value = 0.5
        src.connect(g).connect(this.out)
        src.start(this.nextTime)
        this.ringing[s] = src
        this.gains[s] = g
        this.base[s] = TUNING[s] + n.fret
        this.rate[s] = 1
      }
      if (due.index >= 0) this.queue.push({ time: this.nextTime, index: due.index })
    }
    const c = this.clock
    const done =
      c && !this.locked
        ? this.cue >= this.cues.length && ctx.currentTime >= c.a + (this.cues[this.cues.length - 1].t - c.v) / c.rate + 0.5
        : !this.locked && this.next >= this.freeEnd() && ctx.currentTime >= this.freeTime
    if (done) {
      // played to the end: let the last notes ring
      this.halt(false)
      this.position = 0
      this.end = null
    }
  }

  /** Where playing on our own stops (exclusive position in score.order). */
  private freeEnd() {
    const order = this.score.order
    return Math.min(order.length, this.end ?? order.length)
  }

  /** The next slot due within the look-ahead, if any (and move past it). */
  private due(ctx: AudioContext): Due | null {
    const horizon = ctx.currentTime + LOOKAHEAD
    if (this.locked || this.clock) {
      const c = this.clock
      const cue = this.cues[this.cue]
      const loop = this.locked ? this.video?.loop : null
      // how much earlier than it's heard a note is started: the output's delay, which can
      // be longer than the look-ahead (Bluetooth), and the debug offset
      const early = this.locked ? (ctx.outputLatency || 0) - this.offset : 0
      if (!c || !cue || cue.t >= c.v + (horizon + early - c.a) * c.rate || (loop && cue.t >= loop.end)) return null
      this.cue++
      this.lastT = cue.t
      return { slot: cue.slot, index: cue.index, step: cue.step / c.rate, time: Math.max(ctx.currentTime, c.a + (cue.t - c.v) / c.rate - early) }
    }
    if (this.next >= this.freeEnd() || this.freeTime >= horizon) return null
    const step = 30 / Math.max(30, Math.min(240, this.bpm || 90)) // an eighth note
    const due = { slot: this.score.order[this.next], time: this.freeTime, index: this.next, step }
    this.next++
    this.freeTime += step
    return due
  }

  /**
   * Follow the video's clock: keep a mapping of the audio clock to video time, nudged toward
   * the player's reports, and start over from the video's time when it jumps (seek, loop
   * wrap, stall). False while the video doesn't play (then the synth is quiet).
   */
  private lock(ctx: AudioContext): boolean {
    const v = this.video
    if (!v) {
      this.halt()
      return false
    }
    if (!v.playing) {
      this.silence()
      return false
    }
    const a = ctx.currentTime
    const t = v.now()
    const rate = v.rate || 1
    const cues = this.getCues()
    let c = this.clock
    if (c) {
      const err = t - (c.v + (a - c.a) * c.rate)
      if (Math.abs(err) > JUMP) c = null
      else if (rate !== c.rate) c = { a, v: t, rate }
      else c.v += err * NUDGE
    }
    if (!c) {
      if (this.playing) this.cut()
      this.queue = []
      c = { a, v: t, rate }
      this.lastT = t - 0.03 // (a note just started is still played)
      this.cue = cues.findIndex((q) => q.t > this.lastT)
    } else if (cues !== this.cuesUsed) {
      this.cue = cues.findIndex((q) => q.t > this.lastT) // the tab or the timings changed
    }
    if (this.cue < 0) this.cue = cues.length
    this.clock = c
    this.cuesUsed = cues
    if (!this.playing) {
      this.playing = true
      this.animate()
    }
    return true
  }

  /** A note reached from the ringing one on string `s` by a technique: move the ringing
   * string's pitch (a glide for slides, a step for hammer-ons and pull-offs). Returns
   * whether that was all (true), or whether the note is still picked (shift slide). */
  private link(s: number, technique: string, midi: number, step: number): boolean {
    const src = this.ringing[s]!
    const at = this.nextTime
    const rate = 2 ** ((midi - this.base[s]) / 12)
    const p = src.playbackRate
    if (technique === 's' || technique === 'S') {
      const glide = Math.min(0.12, step * 0.5)
      p.setValueAtTime(this.rate[s], at - glide)
      p.exponentialRampToValueAtTime(rate, at)
    } else p.setValueAtTime(rate, at)
    this.rate[s] = rate
    return technique !== 'S'
  }

  private cursor() {
    const now = this.ctx?.currentTime ?? 0
    while (this.queue.length && this.queue[0].time <= now) this.position = this.queue.shift()!.index
  }
}

export const player = new Player()
