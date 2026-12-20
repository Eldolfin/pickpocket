<script lang="ts">
  import { Check, CircleHelp, Loader2, TriangleAlert } from 'lucide-svelte'
  import { untrack } from 'svelte'
  import { api, type SongDetail } from './api'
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

  // light syntax highlighting, drawn behind a transparent textarea
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
  function highlight(src: string) {
    return (
      src
        .split('\n')
        .map((line) => {
          if (line.startsWith('==')) return `<span class="text-accent">${esc(line)}</span>`
          const m = line.match(/^(bar\s+\d+:)(.*)$/)
          if (!m) return esc(line)
          const body = esc(m[2])
            .replace(/(\|:|:\|x\d+)/g, '<span class="text-sky-300">$1</span>')
            .replace(/(@\S+)/g, '<span class="text-rose-300">$1</span>')
            .replace(/(\(\d+\)\/\d)/g, '<span class="text-fg-3">$1</span>')
          return `<span class="text-fg-3">${m[1]}</span>${body}`
        })
        .join('\n') + '\n'
    )
  }
  const syncScroll = () => backdrop && area && ((backdrop.scrollTop = area.scrollTop), (backdrop.scrollLeft = area.scrollLeft))
</script>

<svelte:window onkeydown={keydown} />

<div class="grid gap-4 lg:grid-cols-2">
  <div class="panel flex h-[80vh] flex-col overflow-hidden">
    <div class="flex h-10 items-center gap-3 border-b border-fg/8 px-4 text-xs text-fg-3">
      <span class="font-mono text-fg-2">tab.txt</span>
      {#if status === 'rendering'}<span class="inline-flex items-center gap-1.5 text-fg-2"><Loader2 size={12} class="animate-spin" /> Rendering</span>
      {:else if dirty}<span class="inline-flex items-center gap-1.5"><span class="size-1.5 rounded-full bg-accent"></span> Edited</span>
      {:else if status === 'ok'}<span class="inline-flex items-center gap-1.5"><Check size={12} class="text-positive" /> Rendered</span>
      {:else if status === 'error'}<span class="inline-flex items-center gap-1.5 text-negative"><TriangleAlert size={12} /> Error</span>{/if}
      <span class="ml-auto hidden items-center gap-1.5 sm:inline-flex"><kbd class="kbd">⌘S</kbd> render now</span>
      <button class="grid size-7 place-items-center rounded-md transition-colors duration-150 ease-out hover:bg-raised hover:text-fg {help ? 'text-fg' : ''}" onclick={() => (help = !help)} aria-label="Syntax help" aria-expanded={help}><CircleHelp size={16} /></button>
    </div>
    {#if help}
      <div class="border-b border-fg/8 bg-ink px-4 py-3 text-xs leading-5 text-fg-2">
        <code class="text-accent">== Verse</code> section ·
        <code>bar 12:</code> one bar per line, blank line = new tab line ·
        <code>3/2</code> fret 3 on string 2 (1 = high e) ·
        <code>(0/5 2/4)</code> played together ·
        <code class="text-fg-3">(7)/3</code> tied ·
        <code class="text-rose-300">@Am</code> chord name ·
        <code class="text-sky-300">|:</code> … <code class="text-sky-300">:|x2</code> repeat
      </div>
    {/if}
    <div class="relative flex-1 overflow-hidden bg-ink font-mono text-[13px] leading-6">
      <pre bind:this={backdrop} aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden px-4 py-3 whitespace-pre text-fg">{@html highlight(text)}</pre>
      <textarea
        bind:this={area}
        bind:value={text}
        onscroll={syncScroll}
        spellcheck="false"
        class="absolute inset-0 size-full resize-none overflow-auto bg-transparent px-4 py-3 whitespace-pre text-transparent caret-accent outline-none selection:bg-accent/30 focus-visible:outline-none"
      ></textarea>
    </div>
    {#if error}
      <pre class="max-h-40 overflow-auto border-t border-negative/30 bg-negative/10 px-4 py-2 text-xs whitespace-pre-wrap text-fg">{error}</pre>
    {/if}
  </div>

  <div class="h-[80vh] overflow-y-auto rounded-2xl pr-1 transition-opacity duration-300 ease-out {status === 'rendering' ? 'opacity-60' : ''}">
    <SheetPreview song={song.id} pages={preview} {version} compact />
  </div>
</div>
