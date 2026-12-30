<script lang="ts">
  import type { BarTiming } from './api'
  import { Repeat } from 'lucide-svelte'
  import { atVideo, barAt, barStart, type YouTubePlayer } from './player.svelte'
  import { inLoop, loopBars } from './practice'

  // The bars of the tab text, by section and tab line: click one to play the video from
  // there; the bar being played is highlighted. Shift-click (or "Select loop" then two
  // clicks) loops the bars in between; a section's loop button loops the whole section.
  let { text, timings, player }: { text: string; timings: BarTiming[]; player: YouTubePlayer } = $props()

  type Row = { heading: string | null; bars: number[]; section: number[] }
  const rows = $derived.by(() => {
    const out: Row[] = []
    let cur: Row | null = null
    let heading: string | null = null
    let section: number[] = [] // the bars of the current section, shared by its rows
    for (const line of text.split('\n')) {
      const h = line.match(/^==\s*(.*)$/)
      const b = line.match(/^bar\s+(\d+):/)
      if (h) {
        heading = h[1].trim()
        section = []
        cur = null
      } else if (b) {
        if (!cur) out.push((cur = { heading, bars: [], section }))
        heading = null
        cur.bars.push(Number(b[1]))
        section.push(Number(b[1]))
      } else if (!line.trim()) cur = null
    }
    return out
  })
  const timed = $derived(new Set(timings.map((t) => t.bar)))
  const playingBar = atVideo(() => player, (t) => barAt(timings, t))
  const current = $derived(playingBar.current)

  let selecting = $state(false) // the next click(s) pick a loop
  let anchor = $state<number | null>(null) // first bar of a loop being picked / last bar clicked

  function click(bar: number, e: MouseEvent) {
    if (e.shiftKey || selecting) {
      const from = e.shiftKey ? (anchor ?? current ?? bar) : (anchor ?? bar)
      loopBars(player, timings, from, bar)
      // in select mode the first click loops one bar, the second extends it
      if (selecting && anchor != null) {
        selecting = false
        anchor = null
      } else anchor = bar
      return
    }
    anchor = bar
    const t = barStart(timings, bar)
    if (t != null) player.seek(t)
  }

  function toggleSelect() {
    selecting = !selecting
    anchor = null
  }

  function loopSection(bars: number[]) {
    const known = bars.filter((b) => timed.has(b))
    if (known.length) loopBars(player, timings, Math.min(...known), Math.max(...known))
  }
</script>

{#if timings.length === 0}
  <p class="text-sm text-fg-3">No bar timings for this song. Process the video again to get them</p>
{:else}
  <div class="mb-3 flex flex-wrap items-center gap-x-3 gap-y-2 text-sm text-fg-3">
    <p class="min-w-0 flex-1">
      {#if selecting}
        {anchor == null ? 'Click the first bar of the loop' : 'Click the last bar of the loop'}
      {:else}
        Click a bar to play the video from there, <span class="pointer-coarse:hidden">shift-click another to loop the bars in between</span><span class="pointer-fine:hidden">or select bars to loop</span>
      {/if}
    </p>
    <button
      class="inline-flex h-7 items-center gap-1.5 rounded-md border px-2 text-xs pointer-coarse:h-10 transition-colors duration-150 ease-out {selecting ? 'border-accent/40 bg-accent/10 text-accent' : 'border-fg/8 bg-raised text-fg-2 hover:bg-raised-hover hover:text-fg'}"
      aria-pressed={selecting}
      onclick={toggleSelect}
      title="Pick the first and last bar of a loop"
    >
      <Repeat size={12} /> {selecting ? 'Cancel' : 'Select loop'}
    </button>
  </div>
  <div class="space-y-2">
    {#each rows as row}
      {#if row.heading}
        <div class="flex items-center gap-2 pt-2">
          <h3 class="text-sm font-medium text-fg">{row.heading}</h3>
          <button
            class="grid size-6 place-items-center rounded-md text-fg-3 pointer-coarse:size-9 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-30"
            disabled={!row.section.some((b) => timed.has(b))}
            onclick={() => loopSection(row.section)}
            title={`Loop ${row.heading}`}
            aria-label={`Loop ${row.heading}`}><Repeat size={12} /></button
          >
        </div>
      {/if}
      <div class="flex flex-wrap gap-1">
        {#each row.bars as bar}
          <button
            class="h-7 min-w-9 rounded-md border px-1.5 font-mono text-xs tabular-nums transition-colors duration-150 ease-out disabled:cursor-default disabled:opacity-30 {current === bar
              ? 'border-accent bg-accent text-on-accent transition-none'
              : inLoop(player, bar)
                ? 'border-accent/40 bg-accent/10 text-accent hover:bg-accent/15'
                : 'border-fg/8 bg-surface text-fg-2 hover:bg-raised hover:text-fg'}"
            disabled={!timed.has(bar)}
            title={timed.has(bar) ? selecting ? `Loop bar ${bar}` : `Play bar ${bar}` : `No timing for bar ${bar}`}
            onclick={(e) => click(bar, e)}>{bar}</button
          >
        {/each}
      </div>
    {/each}
  </div>
{/if}
