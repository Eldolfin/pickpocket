<script lang="ts" module>
  import type { NoteConfidence } from './api'
  /** An uncertain note as written in the text (`7/3`, `(7)/3`) and its confidence data. */
  export type ReviewNote = { token: string; n: NoteConfidence }
</script>

<script lang="ts">
  import { Check, ChevronLeft, ChevronRight, Play, ScanSearch, X } from 'lucide-svelte'
  import { file, type SongDetail } from './api'

  // Review mode (above the editor text): one uncertain note at a time, the strip crop it
  // was read from next to the value read; accept it or type a fix.
  let {
    song,
    note,
    index,
    total,
    onAccept,
    onFix,
    onMove,
    onPlay,
    onClose,
  }: {
    song: SongDetail
    note: ReviewNote | null // null: nothing left to check
    index: number
    total: number
    onAccept: () => void
    onFix: (token: string) => void
    onMove: (step: number) => void
    onPlay: (() => void) | null
    onClose: () => void
  } = $props()

  // the page the note was read on (older songs: the first page showing its bar)
  const page = $derived.by(() => {
    if (!note) return null
    const n = note.n
    return (
      (n.page != null ? song.page_list.find((p) => p.index === n.page) : null) ??
      song.page_list.find((p) => p.bars?.includes(n.bar)) ??
      null
    )
  })
  const located = $derived(note?.n.bbox != null && note.n.page != null && page?.index === note.n.page)

  // crop around the note: the strip's full height, ~4 times as wide, the note boxed
  let canvas: HTMLCanvasElement | undefined = $state()
  let box = $state<{ x: number; y: number; w: number; h: number } | null>(null)
  $effect(() => {
    const src = page ? file(song.id, page.image) : null
    const bbox = located ? note!.n.bbox! : null
    box = null
    if (!src || !canvas) return
    const img = new Image()
    let live = true
    img.onload = () => {
      if (!live || !canvas) return
      const W = img.naturalWidth
      const H = img.naturalHeight
      let sx = 0
      let sw = W
      if (bbox) {
        sw = Math.min(W, Math.round(H * 4))
        const cx = (bbox[0] + bbox[2] / 2) * W
        sx = Math.round(Math.min(Math.max(cx - sw / 2, 0), W - sw))
      }
      canvas.width = sw
      canvas.height = H
      canvas.getContext('2d')?.drawImage(img, sx, 0, sw, H, 0, 0, sw, H)
      if (bbox) {
        const pad = 0.15 * H * bbox[3] + 3
        box = {
          x: (bbox[0] * W - sx - pad) / sw,
          y: (bbox[1] * H - pad) / H,
          w: (bbox[2] * W + 2 * pad) / sw,
          h: (bbox[3] * H + 2 * pad) / H,
        }
      }
    }
    img.src = src
    return () => {
      live = false
    }
  })

  // the fix field: a fret (`8`, keeps the string and tie) or a whole note (`8/3`)
  let value = $state('')
  let invalid = $state(false)
  let input: HTMLInputElement | undefined = $state()
  const key = $derived(note ? `${note.n.bar}:${note.n.event}:${note.n.note}` : '')
  $effect(() => {
    key
    value = note?.token ?? ''
    invalid = false
    queueMicrotask(() => input?.select())
  })
  function submit(e: SubmitEvent) {
    e.preventDefault()
    if (!note) return
    const v = value.trim()
    let token: string | null = null
    if (/^\d+$/.test(v)) token = note.token.replace(/\d+/, v)
    else if (/^\(?\d+\)?\/\d+$/.test(v)) token = v
    if (token == null) {
      invalid = true
      return
    }
    if (token === note.token) onAccept()
    else onFix(token)
  }
  function keydown(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      e.preventDefault()
      onClose()
    }
  }

  const iconBtn =
    'grid size-7 place-items-center rounded-md pointer-coarse:size-10 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40'
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="border-b border-fg/8" onkeydown={keydown}>
  <div class="flex min-h-10 items-center gap-3 px-4 py-1 text-xs text-fg-3">
    <span class="inline-flex items-center gap-1.5 text-fg-2"><ScanSearch size={14} class="text-accent" /> Review</span>
    {#if note}<span class="font-mono tabular-nums">{index + 1} / {total}</span>{/if}
    <span class="hidden sm:inline">least sure first</span>
    <div class="ml-auto flex items-center gap-1">
      <button class={iconBtn} disabled={total < 2} onclick={() => onMove(-1)} title="Previous uncertain note" aria-label="Previous uncertain note"><ChevronLeft size={16} /></button>
      <button class={iconBtn} disabled={total < 2} onclick={() => onMove(1)} title="Next uncertain note (⌥N)" aria-label="Next uncertain note"><ChevronRight size={16} /></button>
      <button class={iconBtn} onclick={onClose} title="Close the review (Esc)" aria-label="Close the review"><X size={16} /></button>
    </div>
  </div>
  {#if note}
    <div class="relative bg-white">
      <canvas bind:this={canvas} class="block h-auto w-full {page ? '' : 'hidden'}"></canvas>
      {#if box}
        <div
          class="pointer-events-none absolute rounded-sm outline-2 outline-accent"
          style="left: {box.x * 100}%; top: {box.y * 100}%; width: {box.w * 100}%; height: {box.h * 100}%"
        ></div>
      {/if}
    </div>
    {#if !page}
      <p class="bg-ink px-4 py-2 text-xs text-fg-3">No strip found for bar {note.n.bar}</p>
    {:else if !located}
      <p class="bg-ink px-4 py-2 text-xs text-fg-3">Page {page.index + 1}: re-run the video to see exactly where this note was read</p>
    {/if}
    <form class="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3" onsubmit={submit}>
      <div class="flex items-baseline gap-3">
        <span class="font-mono text-2xl text-fg">{note.token}</span>
        <span class="text-xs text-fg-3">
          string {note.n.string} · bar {note.n.bar} · <span class="tabular-nums">{Math.round(note.n.confidence * 100)}%</span> sure
        </span>
      </div>
      <div class="flex items-center gap-2 sm:ml-auto">
        <input
          bind:this={input}
          bind:value
          oninput={() => (invalid = false)}
          aria-label="Correct value"
          aria-invalid={invalid}
          title="A fret (8) or a note (8/3); Enter keeps the value as is when unchanged"
          class="h-9 w-24 rounded-lg border bg-ink px-2 font-mono text-base text-fg outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none sm:text-sm {invalid
            ? 'border-negative'
            : 'border-fg/8'}"
          autocomplete="off"
          spellcheck="false"
        />
        <button class="btn-primary">
          <Check size={16} />
          {value.trim() === note.token ? 'Accept' : 'Fix'}
        </button>
        {#if onPlay}
          <button type="button" class="btn-ghost px-3" onclick={onPlay} title="Play the bar in the video" aria-label="Play the bar in the video"><Play size={16} /></button>
        {/if}
      </div>
      {#if invalid}<p class="w-full text-xs text-negative">Type a fret (8) or a note (8/3)</p>{/if}
    </form>
  {:else if total}
    <p class="flex items-center gap-3 px-4 py-3 text-sm text-fg-2">
      This note was edited in the text
      <button class="btn-ghost" onclick={() => onMove(0)}>Next note <ChevronRight size={16} /></button>
    </p>
  {:else}
    <p class="flex items-center gap-2 px-4 py-3 text-sm text-fg-2"><Check size={16} class="text-positive" /> Every uncertain note has been checked</p>
  {/if}
</div>
