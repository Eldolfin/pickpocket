<script lang="ts">
  import { AArrowDown, AArrowUp, Music, Pause, Play, Video, X } from 'lucide-svelte'
  import { onMount, tick, untrack } from 'svelte'
  import { registerActions, shortcutHint } from './actions.svelte'
  import type { BarTiming } from './api'
  import { player as synth } from './playback.svelte'
  import SoundPicker from './SoundPicker.svelte'
  import { slotAt, slotStart, timingAt, type YouTubePlayer } from './player.svelte'
  import type { Bar, Score } from './tab'

  // Fullscreen sheet in large type that follows the video (by its bar and note timings) or the
  // synth. The sheet is drawn once; a requestAnimationFrame loop reads the playback position,
  // moves the highlight by toggling classes on the bar/slot elements, and glides the sheet
  // with a transform so the playing line sits in the upper third, the next lines below it
  // (during the last bar of a line, the sheet moves toward the next one note by note).
  let { text, timings, player, onclose }: { text: string; timings: BarTiming[]; player: YouTubePlayer; onclose: () => void } = $props()

  const SIZE_KEY = 'vtt.prompter.size'
  const SIZES = [14, 16, 18, 20, 22, 26, 30, 36, 42]
  let size = $state(Number(localStorage.getItem(SIZE_KEY)) || 22)
  $effect(() => localStorage.setItem(SIZE_KEY, String(size)))
  const resize = (step: number) => {
    const i = SIZES.findIndex((s) => s >= size)
    size = SIZES[Math.max(0, Math.min(SIZES.length - 1, (i < 0 ? SIZES.length - 1 : i) + step))]
  }

  // follow the synth if it's what's playing, else the video
  let source = $state<'video' | 'synth'>(untrack(() => (synth.playing || timings.length === 0 ? 'synth' : 'video')))
  const playing = $derived(source === 'synth' ? synth.playing : player.playing)

  // the synth plays this text while the teleprompter is open (the editor's TabPlayer may have
  // loaded unsaved text: it's put back on close)
  const previous = untrack(() => synth.score)
  // here the synth keeps the video's timing (when known), not a fixed tempo
  untrack(() => {
    synth.stop()
    synth.timed = true
  })
  synth.load(untrack(() => text))
  const score: Score = untrack(() => synth.score)

  const sections = (() => {
    const out: { name: string; lines: Bar[][] }[] = []
    for (const b of score.bars) {
      if (b.sectionStart || out.length === 0) out.push({ name: b.section, lines: [] })
      const sec = out[out.length - 1]
      if (b.lineStart || sec.lines.length === 0) sec.lines.push([])
      sec.lines[sec.lines.length - 1].push(b)
    }
    return out
  })()
  const indexOf = new Map<number, number>() // bar number -> index in score.bars
  score.bars.forEach((b, i) => {
    if (!indexOf.has(b.number)) indexOf.set(b.number, i)
  })

  const chordAt = (bar: Bar, i: number) => bar.chords.find((c) => c.slot === i)?.name ?? ''
  const fretAt = (bar: Bar, i: number, string: number) => {
    const n = bar.slots[i].notes.find((n) => n.string === string)
    return n ? (n.dead ? 'x' : n.tied ? `(${n.fret})` : String(n.fret)) + (n.technique ?? '') : ''
  }

  let root: HTMLDivElement
  let view: HTMLDivElement
  let sheet: HTMLDivElement

  // ---------------------------------------------------------------- follow loop (no reactivity)

  let y = 0 // current offset of the sheet (px), eased toward `target`
  let target = 0
  let shown = NaN // offset last written to the transform
  let curBar = -1 // index of the highlighted bar (-1: none)
  let curIdx = -1 // index of the highlighted slot in it
  let curSlot: HTMLElement | null = null
  let nextBar = -1 // index of the bar played after it (-1: none)
  let progress = 0 // share of the bar's slots played
  let manual = false // scrolled by hand since the bar changed: the target stays
  let stale = true // recompute the target even if the bar didn't change (resize, seek)

  const BAR_ON = ['cur']
  const SLOT_ON = ['cur-slot']

  function barEl(i: number) {
    return sheet.querySelector<HTMLElement>(`[data-bar="${i}"]`)
  }

  function maxOffset() {
    return Math.max(0, sheet.offsetHeight - view.clientHeight * 0.5)
  }

  function follow(i: number) {
    const el = barEl(i)
    if (!el) return
    // the playing row in the upper third: the rows to come stay in view below it
    let top = el.offsetTop
    // the last bar of a row: glide toward the next row as its notes are played
    const next = nextBar >= 0 ? barEl(nextBar) : null
    if (next && next.offsetTop > top) top += (next.offsetTop - top) * progress
    target = Math.max(0, Math.min(maxOffset(), top - view.clientHeight * 0.28))
  }

  /** The bar played after bar `bar` (synth: from order position `pos`; video: after `timing`). */
  function barAfter(bar: number, pos: number, timing: BarTiming | null): number {
    if (timing) {
      const next = timings[timings.indexOf(timing) + 1]
      return next ? (indexOf.get(next.bar) ?? -1) : -1
    }
    for (let k = pos + 1; k < score.order.length; k++) if (score.order[k].bar !== bar) return score.order[k].bar
    return -1
  }

  function frame(now: number, last: number) {
    let bar = -1
    let idx = -1
    let timing: BarTiming | null = null
    if (source === 'synth') {
      const s = synth.playing || synth.position > 0 ? score.order[synth.position] : null
      if (s) {
        bar = s.bar
        idx = score.bars[bar].slots.indexOf(s)
      }
    } else {
      const t = player.shown()
      timing = timingAt(timings, t)
      bar = timing ? (indexOf.get(timing.bar) ?? -1) : -1
      if (timing && bar >= 0) idx = slotAt(timing, score.bars[bar].slots.length, t)
    }
    const barChanged = bar !== curBar
    if (barChanged) {
      if (curBar >= 0) barEl(curBar)?.classList.remove(...BAR_ON)
      if (bar >= 0) barEl(bar)?.classList.add(...BAR_ON)
      curBar = bar
      manual = false
      stale = true
    }
    if (barChanged || idx !== curIdx) {
      const slotEl = bar >= 0 && idx >= 0 ? (barEl(bar)?.querySelector<HTMLElement>(`[data-slot="${idx}"]`) ?? null) : null
      if (slotEl !== curSlot) {
        curSlot?.classList.remove(...SLOT_ON)
        slotEl?.classList.add(...SLOT_ON)
        curSlot = slotEl
      }
      curIdx = idx
      if (bar >= 0) {
        nextBar = barAfter(bar, synth.position, timing)
        progress = Math.max(0, idx) / Math.max(1, score.bars[bar].slots.length)
        if (!manual) stale = true
      }
    }
    if (stale && curBar >= 0) follow(curBar)
    stale = false
    // ease toward the target, independent of the frame rate
    const dt = Math.min(100, now - last)
    y += (target - y) * (1 - Math.exp(-dt / 140))
    if (Math.abs(target - y) < 0.5) y = target
    if (Math.abs(y - shown) >= 0.5 || Number.isNaN(shown)) {
      sheet.style.transform = `translate3d(0, ${-Math.round(y * 2) / 2}px, 0)`
      shown = y
    }
    raf = requestAnimationFrame((t) => frame(t, now))
  }
  let raf = 0

  /** Scroll by hand (wheel, keys, drag): sticks until the playing bar changes. */
  function scrollBy(dy: number, instant = true) {
    manual = true
    target = Math.max(0, Math.min(maxOffset(), target + dy))
    if (instant) y = target
  }

  $effect(() => {
    void size // after a size change, re-place the playing row
    tick().then(() => (stale = true))
  })

  // ---------------------------------------------------------------- controls

  function toggle() {
    if (source === 'synth') synth.toggle()
    else player.togglePlay()
  }

  function setSource(s: 'video' | 'synth') {
    if (s === source) return
    if (source === 'synth') synth.locked ? synth.stop() : synth.pause() // (locked: it would come back with the video)
    else if (player.playing) player.togglePlay()
    source = s
  }

  function seek(bar: Bar, i: number) {
    if (source === 'synth') {
      const idx = score.order.indexOf(bar.slots[i])
      if (idx >= 0) synth.seek(idx)
    } else {
      // this playing of the bar if it's the one going on (repeats), else its first one
      const now = timingAt(timings, player.now())
      const timing = now?.bar === bar.number ? now : timings.find((b) => b.bar === bar.number)
      if (timing) player.seek(slotStart(timing, bar.slots.length, i))
    }
    stale = true
  }

  // the page's shortcuts stay (sections, loop, speed), these win while it's open
  $effect(() =>
    registerActions([
      { id: 'prompter.toggle', group: 'Teleprompter', label: 'Play / pause what it follows', keys: ['Space'], run: toggle },
      { id: 'prompter.down', group: 'Teleprompter', label: 'Scroll down', keys: ['ArrowDown'], run: () => scrollBy(view.clientHeight * 0.3, false) },
      { id: 'prompter.up', group: 'Teleprompter', label: 'Scroll up', keys: ['ArrowUp'], run: () => scrollBy(-view.clientHeight * 0.3, false) },
      { id: 'prompter.close', group: 'Teleprompter', label: 'Close the teleprompter', keys: ['Escape'], run: onclose },
    ]),
  )

  // scrolling by hand: non-passive listeners, the page must not scroll instead
  function wheel(e: WheelEvent) {
    e.preventDefault()
    scrollBy(e.deltaY * (e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? view.clientHeight : 1))
  }
  let touchY: number | null = null
  function touchmove(e: TouchEvent) {
    const ty = e.touches[0]?.clientY
    if (ty == null) return
    if (touchY != null) {
      e.preventDefault()
      scrollBy(touchY - ty)
    }
    touchY = ty
  }
  const touchend = () => (touchY = null)

  onMount(() => {
    const html = document.documentElement
    const overflow = html.style.overflow
    html.style.overflow = 'hidden'
    view.addEventListener('wheel', wheel, { passive: false })
    view.addEventListener('touchmove', touchmove, { passive: false })
    view.addEventListener('touchend', touchend)
    raf = requestAnimationFrame((t) => frame(t, t))
    const ro = new ResizeObserver(() => (stale = true))
    ro.observe(view)

    // large screens: real fullscreen (closes with it); elsewhere the overlay fills the window
    let full = false
    root.requestFullscreen?.()?.then(() => (full = true), () => {})
    const fsChange = () => {
      if (full && !document.fullscreenElement) onclose()
    }
    document.addEventListener('fullscreenchange', fsChange)

    // keep the screen on, it's on a music stand
    let lock: WakeLockSentinel | null = null
    navigator.wakeLock?.request('screen').then((l) => (lock = l), () => {})

    return () => {
      cancelAnimationFrame(raf)
      ro.disconnect()
      view.removeEventListener('wheel', wheel)
      view.removeEventListener('touchmove', touchmove)
      view.removeEventListener('touchend', touchend)
      document.removeEventListener('fullscreenchange', fsChange)
      if (document.fullscreenElement === root) document.exitFullscreen().catch(() => {})
      lock?.release().catch(() => {})
      html.style.overflow = overflow
      if (source === 'synth') synth.pause()
      synth.timed = false
      if (previous !== synth.score && previous.order.length) {
        synth.score = previous
        if (synth.position >= previous.order.length) synth.position = 0
      }
    }
  })
</script>

<div bind:this={root} class="fixed inset-0 z-50 flex flex-col bg-page text-fg" role="dialog" aria-modal="true" aria-label="Teleprompter">
  <div class="flex h-14 shrink-0 items-center gap-2 border-b border-fg/8 px-3 sm:px-5">
    <button
      class="grid size-9 place-items-center rounded-full bg-accent text-on-accent transition-[background-color,transform] duration-150 ease-out hover:bg-accent-hover active:scale-[0.96] disabled:pointer-events-none disabled:opacity-40"
      onclick={toggle}
      disabled={source === 'synth' ? score.order.length === 0 : timings.length === 0}
      title={`${playing ? 'Pause' : 'Play'}${shortcutHint('prompter.toggle')}`}
      aria-label={playing ? 'Pause' : 'Play'}
    >
      {#if playing}<Pause size={16} fill="currentColor" />{:else}<Play size={16} fill="currentColor" class="ml-0.5" />{/if}
    </button>
    <div class="inline-flex items-center gap-0.5 rounded-lg border border-fg/8 bg-surface p-0.5 text-xs" role="group" aria-label="Follow">
      <button
        class="inline-flex h-7 items-center gap-1.5 rounded-md px-2 pointer-coarse:h-9 transition-colors duration-150 ease-out {source === 'video' ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}"
        aria-pressed={source === 'video'}
        onclick={() => setSource('video')}
        title="Follow the video"><Video size={14} /> Video</button
      >
      <button
        class="inline-flex h-7 items-center gap-1.5 rounded-md px-2 pointer-coarse:h-9 transition-colors duration-150 ease-out {source === 'synth' ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}"
        aria-pressed={source === 'synth'}
        onclick={() => setSource('synth')}
        title="Follow the synth playback"><Music size={14} /> Synth</button
      >
    </div>
    {#if source === 'video' && timings.length === 0}
      <span class="hidden truncate text-xs text-fg-3 sm:inline">No bar timings for this song: follow the synth instead</span>
    {:else if source === 'synth'}
      {#if timings.length}
        <div class="inline-flex items-center gap-0.5 rounded-lg border border-fg/8 bg-surface p-0.5 text-xs" role="group" aria-label="Speed" title="The synth plays in the video's timing">
          {#each [0.5, 0.75, 1] as r}
            <button class="h-7 rounded-md px-2 font-mono tabular-nums pointer-coarse:h-9 {synth.speed === r ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}" aria-pressed={synth.speed === r} onclick={() => synth.setSpeed(r)}>{r}×</button>
          {/each}
        </div>
      {:else}
        <span class="hidden text-xs text-fg-3 tabular-nums sm:inline">{synth.bpm} BPM</span>
      {/if}
      <SoundPicker compact />
    {/if}
    <div class="ml-auto flex items-center gap-1">
      <button class="grid size-9 place-items-center rounded-lg text-fg-2 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:opacity-30" onclick={() => resize(-1)} disabled={size <= SIZES[0]} title="Smaller" aria-label="Smaller"><AArrowDown size={18} /></button>
      <button class="grid size-9 place-items-center rounded-lg text-fg-2 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:opacity-30" onclick={() => resize(1)} disabled={size >= SIZES[SIZES.length - 1]} title="Larger" aria-label="Larger"><AArrowUp size={18} /></button>
      <button class="ml-1 grid size-9 place-items-center rounded-lg border border-fg/8 bg-raised text-fg-2 transition-colors duration-150 ease-out hover:bg-raised-hover hover:text-fg" onclick={onclose} title={`Close${shortcutHint('prompter.close')}`} aria-label="Close"><X size={18} /></button>
    </div>
  </div>

  <!-- the sheet moves inside this window (transform), driven by the follow loop -->
  <div bind:this={view} class="relative min-h-0 flex-1 touch-none overflow-hidden">
    <div bind:this={sheet} class="sheet relative mx-auto max-w-6xl px-4 pt-6 pb-[60vh] will-change-transform sm:px-8" style:font-size="{size}px">
      {#if score.bars.length === 0}
        <p class="pt-20 text-center text-base text-fg-3">Nothing to show: the tab is empty</p>
      {/if}
      {#each sections as sec}
        {#if sec.name}<h3 class="mt-[1.2em] text-[0.8em] font-medium text-fg-2">{sec.name}</h3>{/if}
        {#each sec.lines as line}
          <div class="mt-[0.6em] flex flex-wrap gap-y-[0.7em]">
            {#each line as bar (bar.line)}
              <div
                data-bar={bar.slots[0].bar}
                class="bar relative flex rounded-[0.2em] border-l font-mono leading-[1.25] {bar.repeatStart ? 'border-l-4 border-double border-fg-2' : 'border-fg/25'} {bar.repeatEnd ? 'border-r-4 border-r-fg-2' : ''}"
              >
                <span class="absolute -top-[1.1em] left-[0.25em] font-sans text-[0.5em] text-fg-3 tabular-nums">{bar.number}</span>
                {#each bar.slots as slot, i}
                  <button data-slot={i} class="slot flex min-w-[1.6em] flex-col items-center rounded-[0.15em] px-[0.1em] text-fg" onclick={() => seek(bar, i)} title={`Bar ${bar.number}`}>
                    <span class="h-[1.25em] font-sans text-[0.75em] leading-[1.6] whitespace-nowrap text-accent">{chordAt(bar, i)}</span>
                    {#each [1, 2, 3, 4, 5, 6] as s}
                      <span class="staff w-full text-center"><span class={['px-[0.1em]', slot.notes.some((n) => n.string === s && n.tied) && 'text-fg-3']}>{fretAt(bar, i, s)}</span></span>
                    {/each}
                  </button>
                {/each}
                {#if bar.repeatEnd > 1}<span class="self-end pl-[0.1em] text-[0.6em] text-fg-2">×{bar.repeatEnd}</span>{/if}
              </div>
            {/each}
          </div>
        {/each}
      {/each}
    </div>
  </div>
</div>

<style>
  .staff {
    background: linear-gradient(
      to bottom,
      transparent calc(50% - 0.5px),
      color-mix(in oklab, var(--color-fg) 14%, transparent) calc(50% - 0.5px),
      color-mix(in oklab, var(--color-fg) 14%, transparent) calc(50% + 0.5px),
      transparent calc(50% + 0.5px)
    );
  }
  .staff > span:not(:empty) {
    background: var(--color-page);
    border-radius: 2px;
  }
  .bar {
    transition: background-color 150ms var(--ease-out), box-shadow 150ms var(--ease-out);
  }
  .slot {
    transition: background-color 150ms var(--ease-out);
  }
  @media (hover: hover) {
    .slot:hover {
      background: var(--color-raised);
    }
  }
  /* the playing bar and slot, toggled from the follow loop */
  .bar:global(.cur) {
    transition: none;
    background: color-mix(in oklab, var(--color-accent) 12%, transparent);
    box-shadow: 0 0 0 2px color-mix(in oklab, var(--color-accent) 45%, transparent);
  }
  .bar:global(.cur) .staff > span:not(:empty) {
    background: transparent;
  }
  /* (no transition onto the highlight: it would show late) */
  .slot:global(.cur-slot) {
    transition: none;
    background: color-mix(in oklab, var(--color-accent) 28%, transparent);
  }
  .slot:global(.cur-slot) .staff > span {
    font-weight: var(--font-weight-semibold, 600);
  }
</style>
