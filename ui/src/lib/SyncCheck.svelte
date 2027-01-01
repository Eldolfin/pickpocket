<script lang="ts">
  // Debug view of the timings: the video and the synth sounding together (the synth
  // locked to the video's clock), and a timeline of the audio's attacks against the
  // times the notes were given.
  import { Pause, Play, Repeat } from 'lucide-svelte'
  import type { BarTiming } from './api'
  import { player as synth } from './playback.svelte'
  import type { YouTubePlayer } from './player.svelte'
  import { toggleLoop } from './practice'

  let { id, timings, video }: { id: string; timings: BarTiming[]; video: YouTubePlayer } = $props()

  const SPAN = [-1.5, 3.5] // seconds shown around the video's time

  let onsets = $state.raw<[number, number][]>([])
  $effect(() => {
    fetch(`/files/${id}/onsets.json`)
      .then((r) => (r.ok ? r.json() : { onsets: [] }))
      .then((o) => (onsets = o.onsets))
      .catch(() => (onsets = []))
  })

  let videoVolume = $state(70)
  $effect(() => video.setVolume(videoVolume))

  // every note of the song at its time, labelled fret/string
  const notes = $derived.by(() => {
    const bars = new Map(synth.score.bars.map((b) => [b.number, b]))
    return timings.flatMap((t) =>
      (t.notes ?? []).map((at, i) => ({
        at,
        bar: t.bar,
        label: bars.get(t.bar)?.slots[i]?.notes.map((n) => `${n.fret}/${n.string}`) ?? [],
      })),
    )
  })

  let canvas: HTMLCanvasElement | undefined = $state()
  let now = $state(0)
  $effect(() => {
    let raf = 0
    const draw = () => {
      raf = requestAnimationFrame(draw)
      const g = canvas?.getContext('2d')
      if (!canvas || !g) return
      const t = video.now()
      now = t
      const dpr = window.devicePixelRatio || 1
      const w = canvas.clientWidth
      const h = canvas.clientHeight
      if (canvas.width !== Math.round(w * dpr)) {
        canvas.width = Math.round(w * dpr)
        canvas.height = Math.round(h * dpr)
      }
      g.setTransform(dpr, 0, 0, dpr, 0, 0)
      g.clearRect(0, 0, w, h)
      const x = (s: number) => ((s - t - SPAN[0]) / (SPAN[1] - SPAN[0])) * w
      const style = getComputedStyle(canvas)
      const fg = style.color
      const accent = style.getPropertyValue('--color-accent')
      g.font = '11px ui-monospace, monospace'
      g.textAlign = 'center'
      g.fillStyle = fg
      for (const [at, strength] of onsets) {
        if (at < t + SPAN[0] || at > t + SPAN[1]) continue
        g.globalAlpha = 0.25 + 0.5 * strength
        g.fillRect(x(at) - 1, 40 - 30 * Math.max(0.15, strength), 2, 30 * Math.max(0.15, strength))
      }
      for (const n of notes) {
        if (n.at < t + SPAN[0] || n.at > t + SPAN[1]) continue
        g.globalAlpha = 1
        g.fillStyle = accent
        g.fillRect(x(n.at) - 1, 44, 2, 14)
        n.label.forEach((l, i) => g.fillText(l, x(n.at), 72 + 12 * i))
      }
      g.globalAlpha = 0.6
      g.fillStyle = fg
      g.fillRect(x(t), 0, 1, h)
      g.textAlign = 'left'
      g.fillText('attacks heard', 4, 10)
      g.fillText('tab notes', 4, 56)
    }
    draw()
    return () => cancelAnimationFrame(raf)
  })

  const seek = (e: MouseEvent) => {
    const r = canvas!.getBoundingClientRect()
    video.seek(Math.max(0, now + SPAN[0] + ((e.clientX - r.left) / r.width) * (SPAN[1] - SPAN[0])))
  }
  const toggle = () => (video.playing ? video.pause() : synth.play())
</script>

<div class="panel space-y-3 p-4 text-sm">
  <div class="flex flex-wrap items-center gap-3">
    <button class="btn-primary" onclick={toggle}>
      {#if video.playing}<Pause size={14} /> Pause{:else}<Play size={14} /> Play both{/if}
    </button>
    {#each [0.5, 0.75, 1] as r}
      <button class={['btn-ghost h-8 px-2.5 text-xs', video.rate === r && 'border-accent/50 text-accent']} onclick={() => video.setRate(r)}>{r}×</button>
    {/each}
    <button class={['btn-ghost h-8 px-3 text-xs', video.loop && 'border-accent/50 text-accent']} onclick={() => toggleLoop(video, timings)}>
      <Repeat size={14} /> Loop bar
    </button>
    <span class="ml-auto font-mono text-xs text-fg-3 tabular-nums">{now.toFixed(2)} s</span>
  </div>
  <label class="flex items-center gap-3"><span class="w-28 text-fg-3">Video volume</span>
    <input type="range" min="0" max="100" bind:value={videoVolume} class="flex-1 accent-accent" />
    <span class="w-16 text-right font-mono text-xs tabular-nums">{videoVolume}%</span>
  </label>
  <label class="flex items-center gap-3"><span class="w-28 text-fg-3">Synth volume</span>
    <input type="range" min="0" max="2" step="0.05" value={synth.volume} oninput={(e) => synth.setVolume(+e.currentTarget.value)} class="flex-1 accent-accent" />
    <span class="w-16 text-right font-mono text-xs tabular-nums">{Math.round(synth.volume * 100)}%</span>
  </label>
  <label class="flex items-center gap-3" title="Moves the synth only: if one value fixes everything, the error is a constant delay">
    <span class="w-28 text-fg-3">Synth offset</span>
    <input type="range" min="-0.5" max="0.5" step="0.01" value={synth.offset} oninput={(e) => synth.setOffset(+e.currentTarget.value)} class="flex-1 accent-accent" />
    <span class="w-16 text-right font-mono text-xs tabular-nums">{Math.round(synth.offset * 1000)} ms</span>
  </label>
  <canvas bind:this={canvas} onclick={seek} class="block h-28 w-full cursor-pointer text-fg"></canvas>
</div>
