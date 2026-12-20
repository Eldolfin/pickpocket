<script lang="ts">
  import { Gauge, Pause, Play, Square } from 'lucide-svelte'
  import { onDestroy } from 'svelte'
  import { player } from './playback.svelte'
  import type { Bar } from './tab'

  // `text`: the tab text to play; `showTab`: also draw the tab with a playback cursor
  let { text, showTab = false }: { text: string; showTab?: boolean } = $props()

  $effect(() => player.load(text))
  onDestroy(() => player.stop())

  const score = $derived(player.score)
  const current = $derived(player.current)
  const curBar = $derived(current ? score.bars[current.bar] : null)

  // sections of tab lines of bars, for drawing
  const sections = $derived.by(() => {
    const out: { name: string; lines: Bar[][] }[] = []
    for (const b of score.bars) {
      if (b.sectionStart || out.length === 0) out.push({ name: b.section, lines: [] })
      const sec = out[out.length - 1]
      if (b.lineStart || sec.lines.length === 0) sec.lines.push([])
      sec.lines[sec.lines.length - 1].push(b)
    }
    return out
  })

  // keep the playing bar in view inside the tab panel
  let panel: HTMLDivElement | undefined = $state()
  $effect(() => {
    const bar = current?.bar
    if (!panel || bar == null) return
    const el = panel.querySelector<HTMLElement>(`[data-bar="${bar}"]`)
    if (!el) return
    const top = el.offsetTop - panel.offsetTop
    if (top < panel.scrollTop || top + el.offsetHeight > panel.scrollTop + panel.clientHeight)
      panel.scrollTo({ top: Math.max(0, top - 40), behavior: 'smooth' })
  })

  function keydown(e: KeyboardEvent) {
    const t = e.target as HTMLElement | null
    if (e.key !== ' ' || t?.closest('input, textarea, select, button, [contenteditable]')) return
    e.preventDefault()
    player.toggle()
  }

  const seekSlot = (bar: Bar, i: number) => {
    const idx = player.score.order.indexOf(bar.slots[i])
    if (idx >= 0) player.seek(idx)
  }
  const chordAt = (bar: Bar, i: number) => bar.chords.find((c) => c.slot === i)?.name ?? ''
  const fretAt = (bar: Bar, i: number, string: number) => {
    const n = bar.slots[i].notes.find((n) => n.string === string)
    return n ? (n.tied ? `(${n.fret})` : String(n.fret)) : ''
  }
</script>

<svelte:window onkeydown={keydown} />

<div class="glass overflow-hidden">
  <div class="flex flex-wrap items-center gap-3 px-4 py-2.5 text-sm">
    <button
      class="grid size-9 place-items-center rounded-full bg-gradient-to-br from-amber-400 to-rose-500 text-stone-950 shadow-lg shadow-rose-500/20 transition hover:brightness-110 disabled:opacity-40"
      onclick={() => player.toggle()}
      disabled={score.order.length === 0}
      title={player.playing ? 'Pause (space)' : 'Play (space)'}
      aria-label={player.playing ? 'Pause' : 'Play'}
    >
      {#if player.playing}<Pause size={16} fill="currentColor" />{:else}<Play size={16} fill="currentColor" class="ml-0.5" />{/if}
    </button>
    <button
      class="grid size-8 place-items-center rounded-full border border-white/10 bg-white/5 text-stone-300 transition hover:bg-white/10 disabled:opacity-40"
      onclick={() => player.stop()}
      disabled={!player.playing && player.position === 0}
      title="Stop"
      aria-label="Stop"
    >
      <Square size={12} fill="currentColor" />
    </button>
    <label class="flex items-center gap-2 text-stone-400" title="Tempo (quarter notes per minute)">
      <Gauge size={15} />
      <input type="range" min="30" max="240" step="1" bind:value={player.bpm} class="w-28 accent-amber-400 sm:w-36" />
      <input
        type="number"
        min="30"
        max="240"
        bind:value={player.bpm}
        onchange={() => (player.bpm = Math.max(30, Math.min(240, Math.round(player.bpm || 90))))}
        class="w-14 rounded-md bg-black/30 px-1.5 py-0.5 text-right text-stone-200 tabular-nums outline-none ring-1 ring-white/10 focus:ring-amber-400/50"
      />
      <span class="text-xs">bpm</span>
    </label>
    <span class="ml-auto text-xs text-stone-500 tabular-nums">
      {#if curBar}
        {#if curBar.section}<span class="text-amber-300/80">{curBar.section}</span> ·{/if}
        bar {curBar.number}
      {:else if score.bars.length}
        {score.bars.length} bars · eighth notes
      {:else}
        nothing to play
      {/if}
    </span>
  </div>

  {#if showTab && score.bars.length}
    <div bind:this={panel} class="relative max-h-[42vh] overflow-y-auto border-t border-white/10 px-4 pt-2 pb-4">
      {#each sections as sec}
        {#if sec.name}<div class="mt-2 text-xs font-semibold text-amber-300">{sec.name}</div>{/if}
        {#each sec.lines as line}
          <div class="mt-2 flex flex-wrap gap-y-3">
            {#each line as bar (bar.line)}
              <div
                data-bar={bar.slots[0].bar}
                class="flex border-l font-mono text-[11px] leading-4 transition {bar.repeatStart ? 'border-l-4 border-double border-sky-300/70' : 'border-white/25'} {bar.repeatEnd ? 'border-r-4 border-r-sky-300/70' : ''} {curBar === bar ? 'rounded-sm bg-amber-400/10' : ''}"
              >
                {#each bar.slots as slot, i}
                  <button
                    class="flex min-w-6 flex-col items-center rounded px-0.5 transition hover:bg-white/10 {current === slot ? 'bg-amber-400/25 text-amber-100' : 'text-stone-300'}"
                    onclick={() => seekSlot(bar, i)}
                    title={`Bar ${bar.number}`}
                  >
                    <span class="h-4 text-[10px] whitespace-nowrap text-fuchsia-300">{chordAt(bar, i)}</span>
                    {#each [1, 2, 3, 4, 5, 6] as s}
                      <span class="staff w-full text-center"><span class={['px-0.5', current === slot && 'font-bold', slot.notes.some((n) => n.string === s && n.tied) && 'text-stone-500']}>{fretAt(bar, i, s)}</span></span>
                    {/each}
                  </button>
                {/each}
                {#if bar.repeatEnd > 1}<span class="self-end pl-0.5 text-[10px] text-sky-300">×{bar.repeatEnd}</span>{/if}
              </div>
            {/each}
          </div>
        {/each}
      {/each}
    </div>
  {/if}
</div>

<style>
  /* a staff line behind each string row; fret numbers mask it */
  .staff {
    background: linear-gradient(
      to bottom,
      transparent calc(50% - 0.5px),
      rgb(255 255 255 / 0.14) calc(50% - 0.5px),
      rgb(255 255 255 / 0.14) calc(50% + 0.5px),
      transparent calc(50% + 0.5px)
    );
  }
  .staff > span:not(:empty) {
    background: #1a1714;
    border-radius: 2px;
  }
</style>
