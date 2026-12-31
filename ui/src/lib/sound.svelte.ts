// The guitar sound the user picked (preset + knobs, kept in localStorage), shared by every
// place that plays the synth. The sound itself is made in guitar.ts.

import { GuitarOutput, PRESETS, presetById, renderPluck, type Knobs, type Preset } from './guitar'

/** The preset used until the user picks one. */
export const DEFAULT_PRESET = 'steel'

const KEY = 'vtt.sound'

class Sound {
  preset = $state.raw<Preset>(presetById(DEFAULT_PRESET) ?? PRESETS[0])
  knobs = $state<Knobs>({ ...(presetById(DEFAULT_PRESET) ?? PRESETS[0]).knobs })

  private buffers = new Map<number, AudioBuffer>()
  private outputs: GuitarOutput[] = []
  private last: { ctx: AudioContext; out: AudioNode } | null = null
  private own: { ctx: AudioContext; out: AudioNode } | null = null

  constructor() {
    try {
      const saved = JSON.parse(localStorage.getItem(KEY) ?? 'null')
      const p = saved && presetById(saved.preset)
      if (p) {
        this.preset = p
        const k = { ...p.knobs }
        for (const key of Object.keys(k) as (keyof Knobs)[]) {
          const v = saved.knobs?.[key]
          if (typeof v === 'number' && v >= 0 && v <= 1) k[key] = v
        }
        this.knobs = k
      }
    } catch {
      // nothing saved, or storage unavailable
    }
  }

  /** Whether the knobs moved away from the preset's. */
  get modified() {
    return (Object.keys(this.knobs) as (keyof Knobs)[]).some((k) => Math.abs(this.knobs[k] - this.preset.knobs[k]) > 1e-3)
  }

  select(id: string) {
    const p = presetById(id)
    if (!p) return
    this.preset = p
    this.knobs = { ...p.knobs }
    this.changed(true)
  }

  set(key: keyof Knobs, value: number) {
    this.knobs[key] = Math.max(0, Math.min(1, value))
    this.changed(key === 'brightness' || key === 'decay')
  }

  reset() {
    this.select(this.preset.id)
  }

  /** The buffer of a plucked note (MIDI number) in the current sound, rendered once. */
  pluck(ctx: AudioContext, midi: number, muted = false): AudioBuffer {
    const key = muted ? -midi : midi
    let buf = this.buffers.get(key)
    if (!buf || buf.sampleRate !== ctx.sampleRate) {
      buf = renderPluck(ctx, midi, muted, this.preset, $state.snapshot(this.knobs))
      this.buffers.set(key, buf)
    }
    return buf
  }

  /** The node to connect plucks to, on `ctx` (an output chain following the sound). */
  output(ctx: AudioContext): AudioNode {
    const out = new GuitarOutput(ctx)
    out.apply(this.preset, $state.snapshot(this.knobs))
    this.outputs.push(out)
    this.last = { ctx, out: out.input }
    return out.input
  }

  /** Strum a chord in the current sound, to try it. */
  async preview() {
    let target = this.last
    if (!target || target.ctx.state === 'closed') {
      if (!this.own) {
        const ctx = new AudioContext()
        this.own = { ctx, out: this.output(ctx) }
      }
      target = this.own
    }
    const { ctx, out } = target
    if (ctx.state === 'suspended') await ctx.resume()
    // C major, strummed down, then the top string picked twice
    const notes: [number, number][] = [
      [48, 0],
      [52, 0.03],
      [55, 0.06],
      [60, 0.09],
      [64, 0.12],
      [67, 0.9],
      [72, 1.2],
    ]
    const t0 = ctx.currentTime + 0.05
    for (const [midi, at] of notes) {
      const src = ctx.createBufferSource()
      src.buffer = this.pluck(ctx, midi)
      const g = ctx.createGain()
      g.gain.value = 0.5
      src.connect(g).connect(out)
      src.start(t0 + at)
    }
  }

  private changed(render: boolean) {
    if (render) this.buffers.clear()
    const k = $state.snapshot(this.knobs)
    for (const o of this.outputs) o.apply(this.preset, k)
    try {
      localStorage.setItem(KEY, JSON.stringify({ preset: this.preset.id, knobs: k }))
    } catch {
      // storage unavailable (private mode): the choice just won't persist
    }
  }
}

export const sound = new Sound()
