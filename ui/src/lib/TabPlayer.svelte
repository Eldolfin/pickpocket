<script lang="ts">
  import { Gauge, Pause, Play, Square, Video } from 'lucide-svelte'
  import { onDestroy } from 'svelte'
  import { registerActions, shortcutHint } from './actions.svelte'
  import { player } from './playback.svelte'
  import SoundPicker from './SoundPicker.svelte'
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

  // keep the playing bar in view inside the tab panel (only when the bar changes)
  let panel: HTMLDivElement | undefined = $state()
  const barIndex = $derived(current?.bar)
  $effect(() => {
    const bar = barIndex
    if (!panel || bar == null) return
    const el = panel.querySelector<HTMLElement>(`[data-bar="${bar}"]`)
    if (!el) return
    const top = el.offsetTop - panel.offsetTop
    if (top < panel.scrollTop || top + el.offsetHeight > panel.scrollTop + panel.clientHeight)
      panel.scrollTo({ top: Math.max(0, top - 40), behavior: 'smooth' })
  })

  // highlight the playing bar and slot by toggling classes on just those two elements: when
  // every slot's markup depended on `current`, each note re-ran ~8 effects per slot of the tab
  const BAR_ON = ['cur', 'bg-accent/8', 'transition-none']
  const SLOT_ON = ['cur', 'cur-slot', 'bg-accent/25', 'text-fg', 'transition-none']
  $effect(() => {
    const slot = current
    void sections // re-apply after the tab is redrawn
    if (!panel || !slot) return
    const barEl = panel.querySelector<HTMLElement>(`[data-bar="${slot.bar}"]`)
    const i = score.bars[slot.bar]?.slots.indexOf(slot) ?? -1
    const slotEl = barEl?.querySelector<HTMLElement>(`[data-slot="${i}"]`)
    barEl?.classList.add(...BAR_ON)
    slotEl?.classList.remove('text-fg-2')
    slotEl?.classList.add(...SLOT_ON)
    return () => {
      barEl?.classList.remove(...BAR_ON)
      slotEl?.classList.remove(...SLOT_ON)
      slotEl?.classList.add('text-fg-2')
    }
  })

  // (Space is the video's on the song pages)
  $effect(() =>
    registerActions([
      { id: 'tab.toggle', group: 'Tab playback', label: 'Play / pause the tab', keys: ['Shift+Space'], enabled: () => score.order.length > 0, run: () => player.toggle() },
    ]),
  )

  const seekSlot = (bar: Bar, i: number) => {
    const idx = player.score.order.indexOf(bar.slots[i])
    if (idx >= 0) player.seek(idx)
  }
  const chordAt = (bar: Bar, i: number) => bar.chords.find((c) => c.slot === i)?.name ?? ''
  const fretAt = (bar: Bar, i: number, string: number) => {
    const n = bar.slots[i].notes.find((n) => n.string === string)
    return n ? (n.dead ? 'x' : n.tied ? `(${n.fret})` : String(n.fret)) + (n.technique ?? '') : ''
  }
</script>

<div class="panel overflow-hidden">
  <div class="flex min-h-13 flex-wrap items-center gap-3 px-4 py-2 text-sm">
    <button
      class="grid size-9 place-items-center rounded-full bg-accent text-on-accent transition-[background-color,transform] duration-150 ease-out hover:bg-accent-hover active:scale-[0.96] disabled:pointer-events-none disabled:opacity-40"
      onclick={() => player.toggle()}
      disabled={score.order.length === 0}
      title={(player.playing ? 'Pause' : 'Play') + shortcutHint('tab.toggle')}
      aria-label={player.playing ? 'Pause' : 'Play'}
    >
      {#if player.playing}<Pause size={16} fill="currentColor" />{:else}<Play size={16} fill="currentColor" class="ml-0.5" />{/if}
    </button>
    <button
      class="grid size-8 place-items-center rounded-full border border-fg/8 bg-raised text-fg-2 transition-colors duration-150 ease-out hover:bg-raised-hover hover:text-fg disabled:pointer-events-none disabled:opacity-40"
      onclick={() => player.stop()}
      disabled={!player.playing && !player.locked && player.position === 0}
      title="Stop"
      aria-label="Stop"
    >
      <Square size={12} fill="currentColor" />
    </button>
    {#if player.locked}
      <span class="flex h-7 items-center gap-2 text-xs text-fg-3" title="The synth plays each bar at its time in the video: pause, seek, loop and speed apply to both">
        <Video size={16} /> In time with the video
      </span>
    {:else}
    <label class="flex items-center gap-2 text-fg-3" title="Tempo (quarter notes per minute)">
      <Gauge size={16} />
      <input type="range" min="30" max="240" step="1" bind:value={player.bpm} class="w-28 accent-accent sm:w-36" />
      <input
        type="number"
        min="30"
        max="240"
        bind:value={player.bpm}
        onchange={() => (player.bpm = Math.max(30, Math.min(240, Math.round(player.bpm || 90))))}
        aria-label="Tempo"
        class="h-7 w-14 rounded-md border border-fg/8 bg-ink px-1.5 text-right font-mono text-xs text-fg tabular-nums outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none"
      />
      <span class="text-xs">BPM</span>
    </label>
    {/if}
    <SoundPicker />
    <span class="ml-auto text-xs text-fg-3 tabular-nums">
      {#if curBar}
        {#if curBar.section}<span class="text-fg-2">{curBar.section}</span> ·{/if}
        Bar {curBar.number}
      {:else if score.bars.length}
        {score.bars.length} bars · all eighth notes
      {:else}
        Nothing to play
      {/if}
    </span>
  </div>

  {#if showTab && score.bars.length}
    <div bind:this={panel} class="relative max-h-[42vh] overflow-y-auto border-t border-fg/8 px-4 pt-2 pb-4">
      {#each sections as sec}
        {#if sec.name}<h3 class="mt-3 text-sm font-medium text-fg">{sec.name}</h3>{/if}
        {#each sec.lines as line}
          <div class="mt-2 flex flex-wrap gap-y-3">
            {#each line as bar (bar.line)}
              <div
                data-bar={bar.slots[0].bar}
                class="flex border-l font-mono text-[11px] leading-4 transition-colors duration-150 ease-out {bar.repeatStart ? 'border-l-4 border-double border-fg-2' : 'border-fg/25'} {bar.repeatEnd ? 'border-r-4 border-r-fg-2' : ''}"
              >
                {#each bar.slots as slot, i}
                  <button
                    data-slot={i}
                    class="flex min-w-6 flex-col items-center rounded px-0.5 text-fg-2 transition-colors duration-150 ease-out hover:bg-raised"
                    onclick={() => seekSlot(bar, i)}
                    title={`Bar ${bar.number}`}
                  >
                    <span class="h-4 font-sans text-[10px] whitespace-nowrap text-accent">{chordAt(bar, i)}</span>
                    {#each [1, 2, 3, 4, 5, 6] as s}
                      <span class="staff w-full text-center"><span class={['px-0.5', slot.notes.some((n) => n.string === s && n.tied) && 'text-fg-3']}>{fretAt(bar, i, s)}</span></span>
                    {/each}
                  </button>
                {/each}
                {#if bar.repeatEnd > 1}<span class="self-end pl-0.5 text-[10px] text-fg-2">×{bar.repeatEnd}</span>{/if}
              </div>
            {/each}
          </div>
        {/each}
      {/each}
    </div>
  {/if}
</div>

<style>
  /* a faint staff line behind each string row */
  .staff {
    background: linear-gradient(
      to bottom,
      transparent calc(50% - 0.5px),
      color-mix(in oklab, var(--color-fg) 12%, transparent) calc(50% - 0.5px),
      color-mix(in oklab, var(--color-fg) 12%, transparent) calc(50% + 0.5px),
      transparent calc(50% + 0.5px)
    );
  }
  .staff > span:not(:empty) {
    background: var(--color-surface);
    border-radius: 2px;
  }
  /* on highlighted bars/notes the mask would show as a patch: just let the line through */
  :global(.cur) .staff > span:not(:empty) {
    background: transparent;
  }
  /* the playing slot's frets (`cur-slot` is toggled from the script) */
  :global(.cur-slot) .staff > span {
    font-weight: var(--font-weight-semibold, 600);
  }
</style>
