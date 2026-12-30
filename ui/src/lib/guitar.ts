// The tab synth's guitar sound: plucked strings rendered into AudioBuffers and an output
// chain they play through. Presets and knobs live here; the choice the user made and its
// persistence are in sound.svelte.ts, the scheduling in playback.svelte.ts.
//
// String: Karplus-Strong with a pick-position comb on the excitation, a loop filter whose
// high-frequency loss follows the brightness, two polarisations (slightly detuned, one
// dying faster: the bloom then sustain of a real string), an optional magnetic pickup
// comb and a pick click. Output: drive, body resonances, a tone low-pass, reverb.

/** The user's knobs, 0..1. */
export type Knobs = { brightness: number; decay: number; body: number; reverb: number }

export const KNOBS: { key: keyof Knobs; label: string; hint: string }[] = [
  { key: 'brightness', label: 'Brightness', hint: 'Dark and round to bright and twangy' },
  { key: 'decay', label: 'Sustain', hint: 'How long notes ring' },
  { key: 'body', label: 'Body', hint: 'Resonance of the guitar body' },
  { key: 'reverb', label: 'Room', hint: 'Reverb' },
]

export type Preset = {
  id: string
  name: string
  hint: string
  knobs: Knobs
  /** Where the string is plucked, fraction of its length from the bridge (0: ignore). */
  pick: number
  /** Magnetic pickup position, fraction of the string from the bridge (0: acoustic). */
  pickup: number
  /** Level of the pick click. */
  attack: number
  /** Cents between the two polarisations of the string (0: just one). */
  detune: number
  /** Overdrive, 0..1. */
  drive: number
  /** Body resonances: frequency (Hz), Q, gain in dB at body = 1 (up to 4). */
  modes: [number, number, number][]
  /** Scales the tone low-pass cutoff. */
  tone: number
  /** The first synth of the app (plain Karplus-Strong), to compare. */
  legacy?: boolean
}

export const PRESETS: Preset[] = [
  {
    id: 'steel',
    name: 'Steel acoustic',
    hint: 'Dreadnought with steel strings, picked',
    knobs: { brightness: 0.7, decay: 0.65, body: 0.6, reverb: 0.25 },
    pick: 0.13,
    pickup: 0,
    attack: 0.25,
    detune: 1.2,
    drive: 0,
    modes: [
      [98, 1.2, 6],
      [204, 1.5, 4],
      [420, 2, -3],
      [2900, 1.2, 3],
    ],
    tone: 1,
  },
  {
    id: 'nylon',
    name: 'Nylon',
    hint: 'Classical guitar, plucked with the fingers',
    knobs: { brightness: 0.3, decay: 0.45, body: 0.75, reverb: 0.3 },
    pick: 0.2,
    pickup: 0,
    attack: 0.04,
    detune: 0.6,
    drive: 0,
    modes: [
      [95, 1.1, 7],
      [190, 1.4, 5],
      [800, 1, -2],
    ],
    tone: 0.7,
  },
  {
    id: 'electric',
    name: 'Clean electric',
    hint: 'Solid body, middle pickup, clean amp',
    knobs: { brightness: 0.6, decay: 0.75, body: 0.35, reverb: 0.2 },
    pick: 0.15,
    pickup: 0.2,
    attack: 0.1,
    detune: 0.3,
    drive: 0.06,
    modes: [
      [120, 0.8, 2],
      [2500, 1.5, 5],
      [5000, 1, -6],
    ],
    tone: 0.8,
  },
  {
    id: 'jazz',
    name: 'Mellow jazz',
    hint: 'Hollow body, neck pickup, tone rolled off',
    knobs: { brightness: 0.2, decay: 0.6, body: 0.45, reverb: 0.35 },
    pick: 0.25,
    pickup: 0.3,
    attack: 0.02,
    detune: 0.2,
    drive: 0.04,
    modes: [
      [150, 0.8, 3],
      [700, 1, 2],
      [3000, 1, -6],
    ],
    tone: 0.5,
  },
  {
    id: 'crunch',
    name: 'Crunch',
    hint: 'Bridge pickup into a slightly overdriven amp',
    knobs: { brightness: 0.65, decay: 0.8, body: 0.5, reverb: 0.15 },
    pick: 0.12,
    pickup: 0.1,
    attack: 0.15,
    detune: 0.4,
    drive: 0.5,
    modes: [
      [110, 0.9, 3],
      [1600, 1.2, 4],
      [4500, 1, -9],
    ],
    tone: 0.6,
  },
  {
    id: 'legacy',
    name: 'Old synth',
    hint: 'The sound before, to compare',
    knobs: { brightness: 0.5, decay: 0.5, body: 0, reverb: 0 },
    pick: 0,
    pickup: 0,
    attack: 0,
    detune: 0,
    drive: 0,
    modes: [],
    tone: 1,
    legacy: true,
  },
]

export const presetById = (id: string) => PRESETS.find((p) => p.id === id)

// ---------------------------------------------------------------- strings

const LOW_E = 82.41 // Hz, the decay knob sets the ring time of this note

/** One string polarisation: Karplus-Strong seeded with `exc`, loop filter
 * (1 - S) + S z^-1 (S: loss of highs per period), t60: seconds to fall by 60 dB. */
function string(len: number, sr: number, freq: number, t60: number, S: number, exc: Float32Array) {
  const out = new Float32Array(len)
  const delay = sr / freq - S // the loop filter delays by about S samples
  const g = 0.001 ** (1 / (t60 * freq))
  const init = Math.min(len, exc.length)
  out.set(exc.subarray(0, init))
  for (let n = init; n < len; n++) {
    const t = n - delay // fractional delay by linear interpolation
    const i0 = Math.floor(t)
    const f = t - i0
    const x0 = out[i0] * (1 - f) + out[i0 + 1] * f
    const x1 = out[i0 - 1] * (1 - f) + out[i0] * f
    out[n] = g * ((1 - S) * x0 + S * x1)
  }
  return out
}

/** One period of low-passed noise (one-pole, coefficient `a`), without DC, combed at the
 * pick position (a string plucked at 1/k of its length has no k-th harmonics). */
function excitation(period: number, a: number, pick: number, rms: number | null) {
  const n = Math.ceil(period) + 2
  const e = new Float32Array(n)
  let lp = 0
  for (let i = -n; i < n; i++) {
    lp += a * (Math.random() * 2 - 1 - lp)
    if (i >= 0) e[i] = lp
  }
  if (pick > 0) {
    const d = Math.max(1, Math.round(pick * period))
    const c = Float32Array.from(e)
    for (let i = 0; i < n; i++) e[i] = c[i] - c[(i - d + n) % n]
  }
  let mean = 0
  for (let i = 0; i < n; i++) mean += e[i] / n
  let sq = 0
  for (let i = 0; i < n; i++) {
    e[i] -= mean
    sq += e[i] * e[i]
  }
  const scale = rms == null ? 0.9 : rms / Math.max(1e-6, Math.sqrt(sq / n))
  for (let i = 0; i < n; i++) e[i] *= scale
  return e
}

/** Render a plucked note (MIDI number) with a preset and knobs. `muted`: a dead note, the
 * string damped by the fretting hand: a short dull click. */
export function renderPluck(ctx: BaseAudioContext, midi: number, muted: boolean, p: Preset, k: Knobs): AudioBuffer {
  const sr = ctx.sampleRate
  const freq = 440 * 2 ** ((midi - 69) / 12)
  const period = sr / freq
  const b = clamp01(k.brightness)
  const life = 2 ** ((clamp01(k.decay) - 0.5) * (p.legacy ? 3 : 4)) // 1 at the middle

  let t60: number
  let dur: number
  if (muted) {
    t60 = 0.05
    dur = 0.08
  } else if (p.legacy) {
    t60 = Math.min(5, 3.2 * (110 / freq) ** 0.5) * life
    dur = Math.min(4, t60)
  } else {
    t60 = 2.8 * life * (LOW_E / freq) ** 0.5 // low strings ring longer
    dur = Math.min(4.5, t60)
  }
  const len = Math.max(Math.ceil(period) + 4, Math.floor(sr * dur))

  let out: ReturnType<typeof string>
  if (p.legacy) {
    const exc = excitation(period, muted ? 0.2 : 0.2 + 0.6 * b, 0, null)
    out = string(len, sr, freq, t60, 0.5, exc)
  } else {
    const a = muted ? 0.1 + 0.2 * b : 0.04 + 0.9 * b ** 1.6
    const S = muted ? 0.5 : 0.5 - 0.4 * b
    const exc = excitation(period, a, p.pick, 0.3)
    out = string(len, sr, freq, t60, S, exc)
    if (p.detune > 0 && !muted) {
      const f2 = freq * 2 ** (p.detune / 1200)
      const exc2 = excitation(sr / f2, a, p.pick, 0.3)
      const other = string(len, sr, f2, t60 * 0.55, S, exc2)
      for (let i = 0; i < len; i++) out[i] = 0.65 * out[i] + 0.45 * other[i]
    }
    if (p.pickup > 0) {
      // a pickup hears the string's motion at one point: comb at its position
      const d = Math.max(1, Math.round(p.pickup * period))
      for (let i = len - 1; i >= d; i--) out[i] -= out[i - d]
    }
    let peak = 0
    for (let i = 0; i < len; i++) peak = Math.max(peak, Math.abs(out[i]))
    const scale = (muted ? 0.6 : 0.8) / Math.max(1e-6, peak)
    for (let i = 0; i < len; i++) out[i] *= scale
    if (p.attack > 0) {
      // the pick (or nail) leaving the string: a few ms of bright noise
      const n = Math.min(len, Math.floor(sr * 0.006))
      const tau = sr * 0.0012
      let prev = 0
      for (let i = 0; i < n; i++) {
        const w = Math.random() * 2 - 1
        out[i] += p.attack * (muted ? 1.2 : 0.6) * (w - prev) * Math.exp(-i / tau)
        prev = w
      }
    }
  }

  const fade = Math.min(len, Math.floor(sr * (muted ? 0.03 : 0.05)))
  for (let i = 0; i < fade; i++) out[len - 1 - i] *= i / fade
  const buf = ctx.createBuffer(1, len, sr)
  buf.copyToChannel(out, 0)
  return buf
}

// ---------------------------------------------------------------- output chain

const MODES = 4

/** Everything the plucks go through: input -> high-pass -> drive -> body -> tone ->
 * (dry + reverb) -> compressor -> master -> speakers. `apply` retunes it live. */
export class GuitarOutput {
  readonly input: GainNode
  private ctx: BaseAudioContext
  private shaper: WaveShaperNode
  private post: GainNode
  private modes: BiquadFilterNode[] = []
  private tone: BiquadFilterNode
  private dry: GainNode
  private wet: GainNode
  private drive = -1

  constructor(ctx: BaseAudioContext, destination: AudioNode = ctx.destination) {
    this.ctx = ctx
    this.input = ctx.createGain()
    const hp = ctx.createBiquadFilter()
    hp.type = 'highpass'
    hp.frequency.value = 60
    hp.Q.value = 0.6
    this.shaper = ctx.createWaveShaper()
    this.shaper.oversample = '2x'
    this.post = ctx.createGain()
    let node: AudioNode = this.input.connect(hp).connect(this.shaper).connect(this.post)
    for (let i = 0; i < MODES; i++) {
      const f = ctx.createBiquadFilter()
      f.type = 'peaking'
      f.gain.value = 0
      node = node.connect(f)
      this.modes.push(f)
    }
    this.tone = ctx.createBiquadFilter()
    this.tone.type = 'lowpass'
    this.tone.Q.value = 0.5
    node.connect(this.tone)
    // headroom for six-note chords
    const comp = ctx.createDynamicsCompressor()
    const master = ctx.createGain()
    master.gain.value = 0.6
    this.dry = ctx.createGain()
    this.wet = ctx.createGain()
    const verb = ctx.createConvolver()
    verb.buffer = impulse(ctx)
    this.tone.connect(this.dry).connect(comp)
    this.tone.connect(verb).connect(this.wet).connect(comp)
    comp.connect(master).connect(destination)
  }

  apply(p: Preset, k: Knobs) {
    const now = this.ctx.currentTime
    const first = this.drive < 0
    const glide = (param: AudioParam, v: number) => (first ? param.setValueAtTime(v, now) : param.setTargetAtTime(v, now, 0.03))
    if (p.drive !== this.drive) {
      this.drive = p.drive
      this.shaper.curve = p.drive > 0 ? driveCurve(p.drive) : null
      this.post.gain.value = 1 / (1 + 3 * p.drive)
    }
    for (let i = 0; i < MODES; i++) {
      const m = p.modes[i]
      const f = this.modes[i]
      if (m) {
        glide(f.frequency, m[0])
        glide(f.Q, m[1])
      }
      glide(f.gain, m ? m[2] * clamp01(k.body) : 0)
    }
    const b = clamp01(k.brightness)
    const cutoff = p.legacy ? 4500 * 2 ** ((b - 0.5) * 3) : p.tone * 1800 * 2 ** (b * 3)
    glide(this.tone.frequency, Math.min(cutoff, this.ctx.sampleRate * 0.45))
    const r = clamp01(k.reverb)
    glide(this.dry.gain, 1 - 0.3 * r)
    glide(this.wet.gain, 0.9 * r)
  }
}

/** tanh soft clipping, normalised to reach 1 at full scale. */
function driveCurve(drive: number) {
  const n = 2048
  const gain = 1 + 20 * drive
  const norm = Math.tanh(gain)
  const curve = new Float32Array(n)
  for (let i = 0; i < n; i++) curve[i] = Math.tanh(((i / (n - 1)) * 2 - 1) * gain) / norm
  return curve
}

/** A small room: two channels of decaying noise, darker as it fades. */
function impulse(ctx: BaseAudioContext) {
  const sr = ctx.sampleRate
  const secs = 2.2
  const len = Math.floor(sr * secs)
  const pre = Math.floor(sr * 0.012)
  const buf = ctx.createBuffer(2, len, sr)
  for (let c = 0; c < 2; c++) {
    const d = new Float32Array(len)
    let lp = 0
    for (let i = pre; i < len; i++) {
      const t = (i - pre) / sr
      const a = 0.85 * Math.exp(-t * 1.6) + 0.08 // high frequencies die first
      lp += a * (Math.random() * 2 - 1 - lp)
      d[i] = lp * 10 ** ((-3 * t) / secs) // -60 dB at the end
    }
    buf.copyToChannel(d, c)
  }
  return buf
}

const clamp01 = (v: number) => (Number.isFinite(v) ? Math.max(0, Math.min(1, v)) : 0.5)
