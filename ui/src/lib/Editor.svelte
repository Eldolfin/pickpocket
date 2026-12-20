<script lang="ts">
  import { Check, ChevronLeft, ChevronRight, CircleHelp, Eye, Image, Loader2, TriangleAlert, X } from 'lucide-svelte'
  import { untrack } from 'svelte'
  import { api, file, type SongDetail } from './api'
  import SheetPreview from './SheetPreview.svelte'
  import { go } from './state.svelte'

  let { song, page = null, onSaved }: { song: SongDetail; page?: number | null; onSaved: () => void } = $props()

  // the editor owns the text from here on (the parent reloads `song` after each render)
  let text = $state(untrack(() => song.tab))
  let saved = $state(untrack(() => song.tab))
  let status = $state<'idle' | 'rendering' | 'ok' | 'error'>('idle')
  let error = $state<string | null>(null)
  let version = $state(Date.now())
  let preview = $state(untrack(() => song.preview))
  let help = $state(false)
  let area: HTMLTextAreaElement | undefined = $state()
  let backdrop: HTMLPreElement | undefined = $state()
  const dirty = $derived(text !== saved)

  // a page strip pinned above the text (opened from the Pages view), its bars highlighted
  const pos = $derived(page == null ? -1 : song.page_list.findIndex((p) => p.index === page))
  const pinned = $derived(pos >= 0 ? song.page_list[pos] : null)
  const pinnedBars = $derived(new Set(pinned?.bars ?? []))
  let showRead = $state(true)
  const openPage = (index: number | null) => go(`#/song/${song.id}/edit${index == null ? '' : `/${index}`}`)
  const barNumber = (line: string) => {
    const m = line.match(/^bar\s+(\d+):/)
    return m ? Number(m[1]) : null
  }

  // scroll to the first bar of the pinned page (only when the page changes, not on edits)
  $effect(() => {
    page
    if (area) untrack(scrollToPinned)
  })
  function scrollToPinned() {
    if (!area || !pinned?.bars?.length) return
    const lines = text.split('\n')
    const i = lines.findIndex((l) => pinnedBars.has(barNumber(l) ?? NaN))
    if (i < 0) return
    const offset = lines.slice(0, i).reduce((n, l) => n + l.length + 1, 0)
    area.focus({ preventScroll: true })
    area.setSelectionRange(offset, offset)
    const lh = parseFloat(getComputedStyle(area).lineHeight) || 24
    area.scrollTop = Math.max(0, (i - 2) * lh)
    syncScroll()
  }

  // re-render shortly after typing stops
  let timer: ReturnType<typeof setTimeout>
  $effect(() => {
    text
    clearTimeout(timer)
    if (dirty) timer = setTimeout(render, 1200)
    return () => clearTimeout(timer)
  })

  async function render() {
    if (!dirty || status === 'rendering') return
    status = 'rendering'
    const sent = text
    const res = await api.saveTab(song.id, sent)
    saved = sent
    error = res.error
    status = res.error ? 'error' : 'ok'
    if (!res.error) preview = res.preview
    version = Date.now()
    if (!res.error) onSaved()
  }

  function keydown(e: KeyboardEvent) {
    if ((e.metaKey || e.ctrlKey) && e.key === 's') {
      e.preventDefault()
      clearTimeout(timer)
      render()
    }
  }

  // light syntax highlighting, drawn behind a transparent textarea
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
  function highlight(src: string, marked: Set<number>) {
    return (
      src
        .split('\n')
        .map((line) => {
          if (line.startsWith('==')) return `<span class="text-amber-300 font-semibold">${esc(line)}</span>`
          const m = line.match(/^(bar\s+\d+:)(.*)$/)
          if (!m) return esc(line)
          const body = esc(m[2])
            .replace(/(\|:|:\|x\d+)/g, '<span class="text-sky-300 font-semibold">$1</span>')
            .replace(/(@\S+)/g, '<span class="text-fuchsia-300">$1</span>')
            .replace(/(\(\d+\)\/\d)/g, '<span class="text-stone-500">$1</span>')
          const html = `<span class="text-stone-600">${m[1]}</span>${body}`
          return marked.has(barNumber(line) ?? NaN) ? `<span class="rounded-sm bg-amber-400/15">${html}</span>` : html
        })
        .join('\n') + '\n'
    )
  }
  const syncScroll = () => backdrop && area && ((backdrop.scrollTop = area.scrollTop), (backdrop.scrollLeft = area.scrollLeft))
</script>

<svelte:window onkeydown={keydown} />

<div class="grid gap-4 lg:grid-cols-2">
  <div class="glass flex h-[80vh] flex-col overflow-hidden">
    <div class="flex items-center gap-3 border-b border-white/10 px-4 py-2 text-xs text-stone-400">
      <span class="font-medium text-stone-300">tab.txt</span>
      {#if status === 'rendering'}<span class="inline-flex items-center gap-1 text-amber-300"><Loader2 size={12} class="animate-spin" /> rendering</span>
      {:else if dirty}<span class="inline-flex items-center gap-1"><span class="size-1.5 rounded-full bg-amber-400"></span> edited</span>
      {:else if status === 'ok'}<span class="inline-flex items-center gap-1 text-emerald-300"><Check size={12} /> rendered</span>
      {:else if status === 'error'}<span class="inline-flex items-center gap-1 text-rose-300"><TriangleAlert size={12} /> error</span>{/if}
      <span class="ml-auto hidden sm:inline">⌘S to render now</span>
      <button class="hover:text-stone-200" onclick={() => (help = !help)} aria-label="Syntax help"><CircleHelp size={15} /></button>
    </div>
    {#if help}
      <div class="border-b border-white/10 bg-black/20 px-4 py-3 text-xs leading-relaxed text-stone-400">
        <code class="text-amber-300">== Verse</code> section ·
        <code>bar 12:</code> one bar per line, blank line = new tab line ·
        <code>3/2</code> fret 3 on string 2 (1 = high e) ·
        <code>(0/5 2/4)</code> played together ·
        <code class="text-stone-500">(7)/3</code> tied ·
        <code class="text-fuchsia-300">@Am</code> chord name ·
        <code class="text-sky-300">|:</code> … <code class="text-sky-300">:|x2</code> repeat
      </div>
    {/if}
    {#if pinned}
      <div class="border-b border-white/10 bg-black/20">
        <div class="flex items-center gap-2 px-4 py-1.5 text-xs text-stone-400">
          <span class="font-medium text-stone-300">Page {pinned.index + 1}</span>
          {#if pinned.bars?.length}
            <span>bars {pinned.bars[0]}–{pinned.bars[pinned.bars.length - 1]}</span>
          {:else}
            <span class="text-stone-500">bar numbers unknown (re-run the video to jump to them)</span>
          {/if}
          <div class="ml-auto flex items-center gap-1">
            <button class="rounded px-1.5 py-0.5 {showRead ? 'bg-white/10 text-stone-200' : 'hover:text-stone-200'}" onclick={() => (showRead = true)} title="What was read"><Eye size={13} /></button>
            <button class="rounded px-1.5 py-0.5 {!showRead ? 'bg-white/10 text-stone-200' : 'hover:text-stone-200'}" onclick={() => (showRead = false)} title="Video frame"><Image size={13} /></button>
            <button class="rounded p-0.5 hover:text-stone-200 disabled:opacity-30" disabled={pos <= 0} onclick={() => openPage(song.page_list[pos - 1].index)} aria-label="Previous page"><ChevronLeft size={15} /></button>
            <button class="rounded p-0.5 hover:text-stone-200 disabled:opacity-30" disabled={pos >= song.page_list.length - 1} onclick={() => openPage(song.page_list[pos + 1].index)} aria-label="Next page"><ChevronRight size={15} /></button>
            <button class="rounded p-0.5 hover:text-stone-200" onclick={() => openPage(null)} aria-label="Unpin the page"><X size={15} /></button>
          </div>
        </div>
        <img src={file(song.id, showRead ? pinned.ocr : pinned.image)} alt={`page ${pinned.index + 1}`} class="max-h-[30vh] w-full bg-white object-contain" />
      </div>
    {/if}
    <div class="relative flex-1 overflow-hidden font-mono text-[13px] leading-6">
      <pre bind:this={backdrop} aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden px-4 py-3 whitespace-pre text-stone-200">{@html highlight(text, pinnedBars)}</pre>
      <textarea
        bind:this={area}
        bind:value={text}
        onscroll={syncScroll}
        spellcheck="false"
        class="absolute inset-0 size-full resize-none overflow-auto bg-transparent px-4 py-3 whitespace-pre text-transparent caret-amber-300 outline-none selection:bg-amber-400/30"
      ></textarea>
    </div>
    {#if error}
      <pre class="max-h-40 overflow-auto border-t border-rose-500/30 bg-rose-500/10 px-4 py-2 text-xs whitespace-pre-wrap text-rose-200">{error}</pre>
    {/if}
  </div>

  <div class="h-[80vh] overflow-y-auto rounded-2xl pr-1 transition {status === 'rendering' ? 'opacity-60' : ''}">
    <SheetPreview song={song.id} pages={preview} {version} compact />
  </div>
</div>
