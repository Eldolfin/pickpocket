// Tab playback: a plucked-string synth (Karplus-Strong, rendered into AudioBuffers)
// and a look-ahead scheduler on the Web Audio clock. Every slot is an eighth note.

import { untrack } from 'svelte'
import { parseTab, type Score, type Slot } from './tab'

const TUNING = [64, 59, 55, 50, 45, 40] // MIDI notes of strings 1 (high e) .. 6 (low E)
const LOOKAHEAD = 0.15 // seconds scheduled ahead of the audio clock
const TICK = 25 // ms between scheduler runs

// ---------------------------------------------------------------- synth

const buffers = new Map<number, AudioBuffer>()

/** Karplus-Strong pluck of a MIDI note, rendered once and cached. `muted`: a dead note,
 * the string damped by the fretting hand: a short dull click. */
function pluck(ctx: AudioContext, midi: number, muted = false): AudioBuffer {
  const key = muted ? -midi : midi
  const cached = buffers.get(key)
  if (cached) return cached
  const sr = ctx.sampleRate
  const freq = 440 * 2 ** ((midi - 69) / 12)
  const t60 = muted ? 0.05 : Math.min(5, 3.2 * (110 / freq) ** 0.5) // low strings ring longer
  const dur = muted ? 0.08 : Math.min(4, t60)
  const len = Math.floor(sr * dur)
  const out = new Float32Array(len)
  const period = sr / freq
  const delay = period - 0.5 // the two-point average adds half a sample
  const decay = 0.001 ** (1 / (t60 * freq))
  // excitation: one period of low-passed noise, without DC
  const init = Math.ceil(period) + 1
  let lp = 0
  let mean = 0
  for (let i = 0; i < init; i++) {
    lp += (muted ? 0.2 : 0.5) * (Math.random() * 2 - 1 - lp)
    out[i] = lp
    mean += lp / init
  }
  for (let i = 0; i < init; i++) out[i] = (out[i] - mean) * 0.9
  for (let n = init; n < len; n++) {
    const t = n - delay // fractional delay by linear interpolation
    const i0 = Math.floor(t)
    const f = t - i0
    const a = out[i0] * (1 - f) + out[i0 + 1] * f
    const b = out[i0 - 1] * (1 - f) + out[i0] * f
    out[n] = decay * 0.5 * (a + b)
  }
  const fade = Math.min(len, Math.floor(sr * (muted ? 0.03 : 0.05)))
  for (let i = 0; i < fade; i++) out[len - 1 - i] *= i / fade
  const buf = ctx.createBuffer(1, len, sr)
  buf.copyToChannel(out, 0)
  buffers.set(key, buf)
  return buf
}

// ---------------------------------------------------------------- player

class Player {
  playing = $state(false)
  bpm = $state(90) // quarter notes per minute
  position = $state(0) // index in score.order of the current (or next) slot
  score = $state.raw<Score>({ bars: [], order: [] })
  /** The slot under the cursor (null when stopped at the start). */
  current = $derived<Slot | null>(this.playing || this.position > 0 ? (this.score.order[this.position] ?? null) : null)

  private ctx: AudioContext | null = null
  private out: AudioNode | null = null
  private end: number | null = null // stop before this slot (playing one bar), null: to the end
  private next = 0 // next slot to schedule
  private nextTime = 0
  private queue: { time: number; index: number }[] = []
  private ringing: (AudioBufferSourceNode | null)[] = [null, null, null, null, null, null] // per string
  private gains: (GainNode | null)[] = [null, null, null, null, null, null]
  private base = [0, 0, 0, 0, 0, 0] // MIDI note each ringing source was plucked at
  private rate = [1, 1, 1, 1, 1, 1] // its playback rate (moved by slides, hammer-ons, pull-offs)
  private timer: ReturnType<typeof setInterval> | null = null
  private raf = 0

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

  private audio() {
    if (!this.ctx) {
      const ctx = new AudioContext()
      // a little body and some headroom for six-note chords
      const tone = ctx.createBiquadFilter()
      tone.type = 'lowpass'
      tone.frequency.value = 4500
      const comp = ctx.createDynamicsCompressor()
      const master = ctx.createGain()
      master.gain.value = 0.6
      tone.connect(comp).connect(master).connect(ctx.destination)
      this.ctx = ctx
      this.out = tone
    }
    return this.ctx
  }

  async play() {
    if (this.playing || this.score.order.length === 0) return
    this.end = null
    await this.start()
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
    this.position = from
    this.end = from + this.score.bars[bar].slots.length
    await this.start()
  }

  private async start() {
    const ctx = this.audio()
    if (ctx.state === 'suspended') await ctx.resume()
    if (this.position >= this.score.order.length) this.position = 0
    this.playing = true
    this.next = this.position
    this.nextTime = ctx.currentTime + 0.05
    this.queue = []
    this.schedule()
    this.timer = setInterval(() => this.schedule(), TICK)
    const frame = () => {
      this.cursor()
      if (this.playing) this.raf = requestAnimationFrame(frame)
    }
    this.raf = requestAnimationFrame(frame)
  }

  pause() {
    if (!this.playing) return
    this.halt() // resumes from the slot under the cursor
  }

  stop() {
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
    if (this.timer) clearInterval(this.timer)
    this.timer = null
    cancelAnimationFrame(this.raf)
    this.queue = []
    if (damp) for (let s = 0; s < 6; s++) this.damp(s, this.ctx?.currentTime ?? 0)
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
    const order = this.score.order
    const step = 30 / Math.max(30, Math.min(240, this.bpm || 90)) // an eighth note
    const end = Math.min(order.length, this.end ?? order.length)
    while (this.next < end && this.nextTime < ctx.currentTime + LOOKAHEAD) {
      const slot = order[this.next]
      for (const n of slot.notes) {
        if (n.tied) continue // still ringing from before
        const s = n.string - 1
        if (n.dead) {
          // a muted click, and the string stops ringing
          this.damp(s, this.nextTime)
          const src = ctx.createBufferSource()
          src.buffer = pluck(ctx, TUNING[s], true)
          const g = ctx.createGain()
          g.gain.value = 0.4
          src.connect(g).connect(this.out)
          src.start(this.nextTime)
          continue
        }
        if (n.into && this.ringing[s] && this.link(s, n.into, TUNING[s] + n.fret, step)) continue
        this.damp(s, this.nextTime)
        const src = ctx.createBufferSource()
        src.buffer = pluck(ctx, TUNING[s] + n.fret)
        const g = ctx.createGain()
        g.gain.value = 0.5
        src.connect(g).connect(this.out)
        src.start(this.nextTime)
        this.ringing[s] = src
        this.gains[s] = g
        this.base[s] = TUNING[s] + n.fret
        this.rate[s] = 1
      }
      this.queue.push({ time: this.nextTime, index: this.next })
      this.next++
      this.nextTime += step
    }
    if (this.next >= end && ctx.currentTime >= this.nextTime) {
      // played to the end: let the last notes ring
      this.halt(false)
      this.position = 0
      this.end = null
    }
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
