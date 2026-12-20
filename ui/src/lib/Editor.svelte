<script lang="ts">
  import { Check, CircleHelp, Loader2, ScanSearch, TriangleAlert } from 'lucide-svelte'
  import { untrack } from 'svelte'
  import { api, type NoteConfidence, type SongDetail } from './api'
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

  // light syntax highlighting, drawn behind a transparent textarea; notes the OCR was
  // unsure about (and not edited since) get a wavy underline
  const esc = (s: string) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
  const uncertain = $derived.by(() => {
    const c = song.confidence
    const m = new Map<string, NoteConfidence>()
    for (const n of c?.notes ?? []) if (n.confidence < c!.threshold) m.set(`${n.bar}:${n.event}:${n.note}`, n)
    return m
  })

  // bar content tokens, like `Tokens` in crates/vtt-core/src/tabtext.rs
  const isTiedNote = (s: string) => {
    const word = s.split(' ')[0]
    const i = word.indexOf(')')
    return i >= 0 && word.slice(i + 1).startsWith('/') && /^\d*$/.test(word.slice(1, i))
  }
  function tokens(body: string) {
    const out: { start: number; text: string }[] = []
    let i = 0
    while (i < body.length) {
      if (body[i] === ' ') {
        i++
        continue
      }
      let end: number
      if (body[i] === '(' && !isTiedNote(body.slice(i))) {
        let depth = 0
        end = body.length
        for (let j = i; j < body.length; j++) {
          if (body[j] === '(') depth++
          else if (body[j] === ')' && --depth === 0) {
            end = j + 1
            break
          }
        }
      } else {
        end = body.indexOf(' ', i)
        if (end < 0) end = body.length
      }
      out.push({ start: i, text: body.slice(i, end) })
      i = end
    }
    return out
  }

  type Mark = { start: number; end: number; confidence: number }
  function analyse(src: string) {
    const marks: Mark[] = []
    let offset = 0
    const html = src
      .split('\n')
      .map((line) => {
        const lineStart = offset
        offset += line.length + 1
        if (line.startsWith('==')) return `<span class="text-amber-300 font-semibold">${esc(line)}</span>`
        const m = line.match(/^(bar\s+(\d+):)(.*)$/)
        if (!m) return esc(line)
        const bar = Number(m[2])
        const bodyStart = lineStart + m[1].length
        const body = m[3]
        const note = (text: string, start: number, ev: number, k: number) => {
          const nm = text.match(/^\(?(\d+)\)?\/(\d+)$/)
          const c = nm && uncertain.get(`${bar}:${ev}:${k}`)
          const tied = text.startsWith('(')
          if (nm && c && c.fret === Number(nm[1]) && c.string === Number(nm[2])) {
            marks.push({ start: bodyStart + start, end: bodyStart + start + text.length, confidence: c.confidence })
            const pct = Math.round(c.confidence * 100)
            return `<span class="${tied ? 'text-stone-400' : 'text-orange-200'} underline decoration-orange-400 decoration-wavy underline-offset-4" data-confidence="${pct}">${esc(text)}</span>`
          }
          return tied ? `<span class="text-stone-500">${esc(text)}</span>` : esc(text)
        }
        let out = ''
        let pos = 0
        let ev = 0
        for (const t of tokens(body)) {
          out += esc(body.slice(pos, t.start))
          pos = t.start + t.text.length
          if (t.text === '|:' || /^:\|x\d+$/.test(t.text)) out += `<span class="text-sky-300 font-semibold">${esc(t.text)}</span>`
          else if (t.text.startsWith('@')) out += `<span class="text-fuchsia-300">${esc(t.text)}</span>`
          else if (t.text.startsWith('(') && t.text.endsWith(')') && t.text.includes(' ')) {
            // notes played together
            let inner = '('
            let p = t.start + 1
            t.text
              .slice(1, -1)
              .split(' ')
              .forEach((n, k) => {
                if (k > 0) inner += ' '
                inner += note(n, p, ev, k)
                p += n.length + 1
              })
            out += inner + ')'
            ev++
          } else {
            out += note(t.text, t.start, ev, 0)
            ev++
          }
        }
        out += esc(body.slice(pos))
        return `<span class="text-stone-600">${esc(m[1])}</span>${out}`
      })
      .join('\n')
    return { html: html + '\n', marks }
  }
  const view = $derived(analyse(text))
  const toCheck = $derived([...view.marks].sort((a, b) => a.confidence - b.confidence || a.start - b.start))

  // select the uncertain notes one by one, least confident first
  let checkIndex = $state(0)
  function nextToCheck() {
    if (!area || !toCheck.length) return
    const m = toCheck[checkIndex % toCheck.length]
    checkIndex = (checkIndex + 1) % toCheck.length
    area.focus()
    area.setSelectionRange(m.start, m.end)
    const line = text.slice(0, m.start).split('\n').length - 1
    area.scrollTop = Math.max(0, line * 24 - area.clientHeight / 2) // leading-6
    syncScroll()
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
      {#if toCheck.length}
        <button
          class="inline-flex items-center gap-1 text-orange-300 hover:text-orange-200"
          onclick={nextToCheck}
          title="Notes the OCR was unsure about (wavy underline): click to select them, least sure first"
        >
          <ScanSearch size={13} />
          {toCheck.length} to check
        </button>
      {/if}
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
        <code class="text-sky-300">|:</code> … <code class="text-sky-300">:|x2</code> repeat ·
        <code class="text-orange-200 underline decoration-orange-400 decoration-wavy underline-offset-4">7/3</code> uncertain read, check it against the video
      </div>
    {/if}
    <div class="relative flex-1 overflow-hidden font-mono text-[13px] leading-6">
      <pre bind:this={backdrop} aria-hidden="true" class="pointer-events-none absolute inset-0 overflow-hidden px-4 py-3 whitespace-pre text-stone-200">{@html view.html}</pre>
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
