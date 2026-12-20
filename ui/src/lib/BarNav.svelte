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
  <p class="text-sm text-fg-3">No bar timings for this song. Process the video again to get them</p>
{:else}
  <div class="space-y-2">
    {#each rows as row}
      {#if row.heading}
        <h3 class="pt-2 text-sm font-medium text-fg">{row.heading}</h3>
      {/if}
      <div class="flex flex-wrap gap-1">
        {#each row.bars as bar}
          <button
            class="h-7 min-w-9 rounded-md border px-1.5 font-mono text-xs tabular-nums transition-colors duration-150 ease-out disabled:cursor-default disabled:opacity-30 {current === bar
              ? 'border-accent bg-accent text-on-accent'
              : 'border-fg/8 bg-surface text-fg-2 hover:bg-raised hover:text-fg'}"
            disabled={!timed.has(bar)}
            title={timed.has(bar) ? `Play bar ${bar}` : `No timing for bar ${bar}`}
            onclick={() => play(bar)}>{bar}</button
          >
        {/each}
      </div>
    {/each}
  </div>
{/if}
