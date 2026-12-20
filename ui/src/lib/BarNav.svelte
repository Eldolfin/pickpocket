<script lang="ts">
  import type { BarTiming } from './api'
  import { barAt, barStart, type YouTubePlayer } from './player.svelte'

  // The bars of the tab text, by section and tab line: click one to play the video from
  // there; the bar being played is highlighted.
  let { text, timings, player }: { text: string; timings: BarTiming[]; player: YouTubePlayer } = $props()

  type Row = { heading: string | null; bars: number[] }
  const rows = $derived.by(() => {
    const out: Row[] = []
    let cur: Row | null = null
    let heading: string | null = null
    for (const line of text.split('\n')) {
      const h = line.match(/^==\s*(.*)$/)
      const b = line.match(/^bar\s+(\d+):/)
      if (h) {
        heading = h[1].trim()
        cur = null
      } else if (b) {
        if (!cur) out.push((cur = { heading, bars: [] }))
        heading = null
        cur.bars.push(Number(b[1]))
      } else if (!line.trim()) cur = null
    }
    return out
  })
  const timed = $derived(new Set(timings.map((t) => t.bar)))
  const current = $derived(barAt(timings, player.time))

  function play(bar: number) {
    const t = barStart(timings, bar)
    if (t != null) player.seek(t)
  }
</script>

{#if timings.length === 0}
  <p class="text-sm text-stone-500">No bar timings for this song (process the video again to get them).</p>
{:else}
  <div class="space-y-2">
    {#each rows as row}
      {#if row.heading}
        <h3 class="pt-1 text-xs font-semibold tracking-wide text-amber-300 uppercase">{row.heading}</h3>
      {/if}
      <div class="flex flex-wrap gap-1">
        {#each row.bars as bar}
          <button
            class="min-w-9 rounded-md px-1.5 py-1 font-mono text-xs tabular-nums transition disabled:cursor-default disabled:opacity-30 {current === bar
              ? 'bg-amber-400 text-stone-950 shadow-md shadow-amber-400/30'
              : 'bg-white/5 text-stone-300 ring-1 ring-white/10 hover:bg-white/10'}"
            disabled={!timed.has(bar)}
            title={timed.has(bar) ? `Play bar ${bar}` : `No timing for bar ${bar}`}
            onclick={() => play(bar)}>{bar}</button
          >
        {/each}
      </div>
    {/each}
  </div>
{/if}
