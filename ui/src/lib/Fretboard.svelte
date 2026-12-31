<script lang="ts">
  // A guitar neck showing the notes being played, following the synth (playback.svelte.ts)
  // or the video (bar timings and their note times, see player.svelte.ts). Uses the score
  // loaded in the synth by the TabPlayer next to it. The neck is static SVG: only six dots
  // (one per string) move, by CSS transform, and only when the slot under the cursor changes.
  import { untrack } from 'svelte'
  import { TUNINGS, type BarTiming } from './api'
  import { player as synth } from './playback.svelte'
  import { slotAt, timingAt, type YouTubePlayer } from './player.svelte'
  import type { Bar, Slot } from './tab'

  let {
    timings,
    video,
    tuning = 'standard',
    capo = 0,
  }: { timings: BarTiming[]; video: YouTubePlayer; tuning?: string; capo?: number } = $props()

  const score = $derived(synth.score)
  const byNumber = $derived.by(() => {
    const m = new Map<number, Bar>()
    for (const b of score.bars) if (!m.has(b.number)) m.set(b.number, b)
    return m
  })

  /** The slot played at `t` in the video: its bar playing, then the note times (or evenly spread slots). */
  function videoSlot(t: number): Slot | null {
    const hit = timingAt(timings, t)
    const bar = hit && byNumber.get(hit.bar)
    if (!hit || !bar) return null
    return bar.slots[slotAt(hit, bar.slots.length, t)]
  }

  // the synth while it plays, else the video while it plays, else whichever has a cursor
  const source = $derived<'synth' | 'video' | null>(
    synth.playing ? 'synth' : video.playing ? 'video' : synth.current ? 'synth' : timings.length && video.time > 0 ? 'video' : null,
  )
  // the video's slot: checked every animation frame while it plays (notes can be shorter
  // than the player's ~10/s time updates), but only a new slot reaches the dots
  let atVideo = $state.raw<Slot | null>(null)
  $effect(() => {
    if (source !== 'video') return
    void timings
    void byNumber // (re-run when the score or the timings change)
    if (!video.playing) {
      atVideo = videoSlot(video.time)
      return
    }
    let raf = 0
    const tick = () => {
      const s = videoSlot(video.shown())
      if (s !== atVideo) atVideo = s
      raf = requestAnimationFrame(tick)
    }
    untrack(tick)
    return () => cancelAnimationFrame(raf)
  })
  const slot = $derived(source === 'synth' ? synth.current : source === 'video' ? atVideo : null)

  // ------------------------------------------------------------ geometry (SVG units)
  const capoAt = $derived(Math.max(0, Math.min(24, Math.round(capo) || 0)))
  const frets = $derived.by(() => {
    let max = 0
    for (const b of score.bars) for (const s of b.slots) for (const n of s.notes) max = Math.max(max, n.fret)
    return Math.min(24, Math.max(12, max + capoAt))
  })
  const W = 420
  const LEFT = 30 // nut
  const RIGHT = W - 6
  const TOP = 10
  const GAP = 14 // between strings
  const BOTTOM = TOP + GAP * 5
  const H = BOTTOM + 22
  // real fret spacing (each fret 2^(-1/12) narrower), stretched over the width
  const wire = (n: number) => LEFT + ((RIGHT - LEFT) * (1 - 2 ** (-n / 12))) / (1 - 2 ** (-frets / 12))
  const middle = (n: number) => (n <= 0 ? LEFT - 10 : (wire(n - 1) + wire(n)) / 2)
  const stringY = (s: number) => TOP + GAP * (s - 1) // string 1 (high e) on top, like the tab
  const MARKS = [3, 5, 7, 9, 15, 17, 19, 21]

  // open-string names, string 1..6, from the tuning's label ("Standard (E A D G B E)")
  const names = $derived.by(() => {
    const label = (TUNINGS.find((t) => t.key === tuning) ?? TUNINGS[0]).label
    const notes = label.match(/\(([^)]*)\)/)?.[1].split(/\s+/) ?? []
    return notes.length === 6 ? notes.reverse() : ['E', 'B', 'G', 'D', 'A', 'E']
  })

  // ------------------------------------------------------------ dots
  type Dot = { on: boolean; fret: number; open: boolean; tied: boolean; x: number; glide: boolean; dead: boolean }
  const dots = $state<Dot[]>([1, 2, 3, 4, 5, 6].map(() => ({ on: false, fret: 0, open: false, tied: false, x: LEFT - 10, glide: false, dead: false })))
  const rings: SVGCircleElement[] = []
  const still = typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches

  $effect(() => {
    const notes = slot?.notes ?? []
    const c = capoAt
    void frets // positions depend on the neck's range
    untrack(() => place(notes, c))
  })

  function place(notes: Slot['notes'], c: number) {
    for (let s = 1; s <= 6; s++) {
      const d = dots[s - 1]
      const n = notes.find((n) => n.string === s)
      // only write what changed: each field is its own signal
      if (d.on !== !!n) d.on = !!n
      if (!n) continue
      const x = n.fret === 0 && c === 0 ? LEFT - 10 : middle(n.fret + c)
      // reached by a slide: the dot slides along the string (set before it moves)
      const glide = n.into === 's' || n.into === 'S'
      if (d.glide !== glide) d.glide = glide
      if (d.x !== x) d.x = x
      if (d.fret !== n.fret) d.fret = n.fret
      if (d.open !== (n.fret === 0)) d.open = n.fret === 0
      if (d.tied !== n.tied) d.tied = n.tied
      // a dead note: an x where the open string would be (muted, no fret pressed)
      const dead = !!n.dead
      if (d.dead !== dead) d.dead = dead
      // a pluck: a ring fading out, on the compositor (not for hammer-ons, pull-offs and
      // legato slides: the string isn't picked again)
      const picked = !n.tied && (!n.into || n.into === 'S')
      if (picked && !still)
        rings[s - 1]?.animate(
          [
            { transform: 'scale(1)', opacity: 0.55 },
            { transform: 'scale(2.1)', opacity: 0 },
          ],
          { duration: 420, easing: 'cubic-bezier(0.22, 1, 0.36, 1)' },
        )
    }
  }
</script>

<div class="panel px-3 pt-2 pb-1">
  <div class="flex h-6 items-center gap-2 text-xs text-fg-3">
    <span class="text-fg-2">Fretboard</span>
    <span class="ml-auto">
      {#if source === 'synth'}Following the synth{:else if source === 'video'}Following the video{:else}Play the tab or the video{/if}
    </span>
  </div>
  <svg viewBox="0 0 {W} {H}" class="block w-full select-none" role="img" aria-label="Guitar neck with the notes being played">
    <!-- wood, inlays, frets -->
    <rect x={LEFT} y={TOP - 5} width={RIGHT - LEFT} height={BOTTOM - TOP + 10} rx="2" class="fill-ink" />
    {#each MARKS.filter((m) => m <= frets) as m}
      <circle cx={middle(m)} cy={(TOP + BOTTOM) / 2} r="3.2" class="inlay" />
    {/each}
    {#if frets >= 12}
      <circle cx={middle(12)} cy={stringY(2) + GAP / 2} r="3.2" class="inlay" />
      <circle cx={middle(12)} cy={stringY(4) + GAP / 2} r="3.2" class="inlay" />
    {/if}
    {#if frets >= 24}
      <circle cx={middle(24)} cy={stringY(2) + GAP / 2} r="3.2" class="inlay" />
      <circle cx={middle(24)} cy={stringY(4) + GAP / 2} r="3.2" class="inlay" />
    {/if}
    {#each { length: frets } as _, i}
      <line x1={wire(i + 1)} x2={wire(i + 1)} y1={TOP - 5} y2={BOTTOM + 5} class="fret" />
    {/each}
    <rect x={LEFT - 3} y={TOP - 5} width="3" height={BOTTOM - TOP + 10} class="fill-fg-3" />
    {#each [3, 5, 7, 9, 12, 15, 17, 19, 21, 24].filter((m) => m <= frets) as m}
      <text x={middle(m)} y={H - 4} text-anchor="middle" class="label">{m}</text>
    {/each}
    <!-- strings, low ones thicker -->
    {#each names as name, i}
      <line x1={LEFT} x2={RIGHT} y1={stringY(i + 1)} y2={stringY(i + 1)} stroke-width={0.6 + i * 0.22} class="string" />
      <text x="4" y={stringY(i + 1) + 2.8} class="label">{name}</text>
    {/each}
    {#if capoAt > 0}
      <rect x={middle(capoAt) - 3.5} y={TOP - 7} width="7" height={BOTTOM - TOP + 14} rx="3.5" class="capo" />
    {/if}

    <!-- the notes: one dot per string, moved along it -->
    {#each dots as d, i}
      <g class={['dot', d.on && 'on', d.glide && 'glide', still && 'still']} style:transform="translate({d.x}px, {stringY(i + 1)}px)">
        <circle {@attach (el: SVGCircleElement) => void (rings[i] = el)} r="6" class="ring" opacity="0" />
        <circle r="6" class={[d.tied || d.open ? 'hollow' : 'fill', d.tied && 'tied', d.dead && 'dead']} />
        <text y="2.6" text-anchor="middle" class={d.tied || d.open ? 'num-hollow' : 'num'}>{d.dead ? '×' : d.fret}</text>
      </g>
    {/each}
  </svg>
</div>

<style>
  .inlay {
    fill: color-mix(in oklab, var(--color-fg) 10%, transparent);
  }
  .fret {
    stroke: color-mix(in oklab, var(--color-fg) 28%, transparent);
    stroke-width: 1;
  }
  .string {
    stroke: color-mix(in oklab, var(--color-fg) 45%, transparent);
  }
  .capo {
    fill: var(--color-fg-2);
    opacity: 0.85;
  }
  .label {
    fill: var(--color-fg-3);
    font-family: var(--font-mono);
    font-size: 8px;
  }
  .dot {
    opacity: 0;
    transition:
      transform 140ms var(--ease-out),
      opacity 120ms var(--ease-out);
  }
  .dot.on {
    opacity: 1;
    transition: none; /* shown at once (it would look late), faded out */
  }
  .dot.glide:not(.still) {
    transition:
      transform 220ms cubic-bezier(0.45, 0, 0.55, 1),
      opacity 120ms var(--ease-out);
  }
  .dot.still {
    transition: none;
  }
  .fill {
    fill: var(--color-accent);
  }
  .hollow {
    fill: var(--color-surface);
    stroke: var(--color-accent);
    stroke-width: 1.4;
  }
  .dead {
    stroke: var(--color-fg-3); /* muted: a click, no pitch */
  }
  .tied {
    stroke-dasharray: 2.5 1.6; /* still ringing from before, not plucked */
  }
    .ring {
    fill: none;
    stroke: var(--color-accent);
    stroke-width: 1.2;
    transform-box: fill-box;
    transform-origin: center;
  }
  .num,
  .num-hollow {
    font-family: var(--font-mono);
    font-size: 7.5px;
    font-weight: 600;
  }
  .num {
    fill: var(--color-on-accent);
  }
  .num-hollow {
    fill: var(--color-fg);
  }
</style>
