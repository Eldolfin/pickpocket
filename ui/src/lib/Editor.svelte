<script lang="ts">
  import { Check, CircleHelp, Loader2, TriangleAlert } from 'lucide-svelte'
  import { untrack } from 'svelte'
  import { api, type SongDetail } from './api'
  import Player from './Player.svelte'
  import { player } from './playback.svelte'
  import SheetPreview from './SheetPreview.svelte'

  let { song, onSaved }: { song: SongDetail; onSaved: () => void } = $props()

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

  // light syntax highlighting, drawn behind a transparent textarea; the slot being
  // played is outlined
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
  const fmt = (s: string) =>
    esc(s)
      .replace(/(\|:|:\|x\d+)/g, '<span class="text-sky-300 font-semibold">$1</span>')
      .replace(/(@\S+)/g, '<span class="text-fuchsia-300">$1</span>')
      .replace(/(\(\d+\)\/\d)/g, '<span class="text-stone-500">$1</span>')
  type Cursor = { line: number; start: number; end: number } | null
  function highlight(src: string, cur: Cursor) {
    return (
      src
        .split('\n')
        .map((line, i) => {
          if (line.startsWith('==')) return `<span class="text-amber-300 font-semibold">${esc(line)}</span>`
          const m = line.match(/^(bar\s+\d+:)(.*)$/)
          if (!m) return esc(line)
          let body = fmt(m[2])
          if (cur && cur.line === i) {
            const a = cur.start - m[1].length
            const b = cur.end - m[1].length
            if (a >= 0 && b > a && b <= m[2].length)
              body = `${fmt(m[2].slice(0, a))}<span class="rounded-sm bg-amber-400/30 text-amber-50 ring-1 ring-amber-400/70">${fmt(m[2].slice(a, b))}</span>${fmt(m[2].slice(b))}`
            return `<span class="bg-amber-400/10"><span class="text-amber-400/80">${m[1]}</span>${body}</span>`
          }
          return `<span class="text-stone-600">${m[1]}</span>${body}`
        })
        .join('\n') + '\n'
    )
  }
  const cursor = $derived.by((): Cursor => {
    const slot = player.current
    if (!slot) return null
    const bar = player.score.bars[slot.bar]
    return bar ? { line: bar.line, start: slot.start, end: slot.end } : null
  })

  // follow the playing line
  $effect(() => {
    const line = cursor?.line
    if (line == null || !area || !player.playing) return
    const top = 12 + line * 24 // py-3, leading-6
    if (top < area.scrollTop || top + 24 > area.scrollTop + area.clientHeight) {
      area.scrollTop = Math.max(0, top - area.clientHeight / 3)
      syncScroll()
    }
  })
  const syncScroll = () => backdrop && area && ((backdrop.scrollTop = area.scrollTop), (backdrop.scrollLeft = area.scrollLeft))
</script>

<svelte:window onkeydown={keydown} />

<div class="mb-4"><Player {text} /></div>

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
    <div class="relative flex-1 overflow-hidden font-mono text-[13px] leading-6">
      <pre bind:this={backdrop} aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden px-4 py-3 whitespace-pre text-stone-200">{@html highlight(text, cursor)}</pre>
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
