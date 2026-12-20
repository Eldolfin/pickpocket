<script lang="ts">
  import { Check, CircleHelp, Loader2, ScanSearch, TriangleAlert } from 'lucide-svelte'
  import { autocompletion, closeBrackets, closeBracketsKeymap, completionKeymap } from '@codemirror/autocomplete'
  import { defaultKeymap, history, historyKeymap } from '@codemirror/commands'
  import { bracketMatching, foldGutter, foldKeymap } from '@codemirror/language'
  import { lintGutter, linter, lintKeymap } from '@codemirror/lint'
  import { highlightSelectionMatches, searchKeymap } from '@codemirror/search'
  import { EditorState, RangeSetBuilder, StateEffect, StateField, type Text } from '@codemirror/state'
  import {
    Decoration,
    type DecorationSet,
    drawSelection,
    EditorView,
    highlightActiveLine,
    highlightActiveLineGutter,
    highlightSpecialChars,
    keymap,
    lineNumbers,
  } from '@codemirror/view'
  import { onMount, untrack } from 'svelte'
  import { api, type NoteConfidence, type SongDetail } from './api'
  import { barAt, barStart, type YouTubePlayer } from './player.svelte'
  import SheetPreview from './SheetPreview.svelte'
  import { chordCompletions, lintTab, tabFolding, tabHighlight, tabLanguage } from './tablang'
  import VideoPlayer from './VideoPlayer.svelte'

  let { song, player, onSaved }: { song: SongDetail; player: YouTubePlayer; onSaved: () => void } = $props()

  // the editor owns the text from here on (the parent reloads `song` after each render)
  let text = $state(untrack(() => song.tab))
  let saved = $state(untrack(() => song.tab))
  let status = $state<'idle' | 'rendering' | 'ok' | 'error'>('idle')
  let error = $state<string | null>(null)
  let version = $state(Date.now())
  let preview = $state(untrack(() => song.preview))
  let help = $state(false)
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

  // video sync: the bar being played is highlighted, a click on a `bar N:` label plays it
  const timings = $derived(song.timings ?? [])
  const current = $derived(barAt(timings, player.time))
  const BAR_LABEL = /^bar\s+(\d+):/
  const setPlaying = StateEffect.define<number | null>()
  const playingLine = Decoration.line({ class: 'cm-playing-bar' })
  function playingDecorations(doc: Text, bar: number | null): DecorationSet {
    const b = new RangeSetBuilder<Decoration>()
    if (bar != null)
      for (let i = 1; i <= doc.lines; i++) {
        const line = doc.line(i)
        const m = line.text.match(BAR_LABEL)
        if (m && Number(m[1]) === bar) b.add(line.from, line.from, playingLine)
      }
    return b.finish()
  }
  const playing = StateField.define<{ bar: number | null; deco: DecorationSet }>({
    create: () => ({ bar: null, deco: Decoration.none }),
    update(value, tr) {
      let bar = value.bar
      for (const e of tr.effects) if (e.is(setPlaying)) bar = e.value
      if (bar === value.bar && !tr.docChanged) return value
      return { bar, deco: playingDecorations(tr.state.doc, bar) }
    },
    provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
  })
  const seekOnLabel = EditorView.domEventHandlers({
    click(e, view) {
      const pos = view.posAtCoords({ x: e.clientX, y: e.clientY })
      if (pos == null || !view.state.selection.main.empty) return false
      const line = view.state.doc.lineAt(pos)
      const m = line.text.match(BAR_LABEL)
      if (!m || pos - line.from > m[0].length) return false
      const t = barStart(timings, Number(m[1]))
      if (t != null) player.seek(t)
      return false
    },
  })

  // notes the OCR was unsure about (and not edited since): wavy underline
  const uncertain = $derived.by(() => {
    const c = song.confidence
    const m = new Map<string, NoteConfidence>()
    for (const n of c?.notes ?? []) if (n.confidence < c!.threshold) m.set(`${n.bar}:${n.event}:${n.note}`, n)
    return m
  })
  let uncertainNow = untrack(() => uncertain) // read by the CodeMirror field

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

  type Mark = { from: number; to: number; confidence: number }
  /** Uncertain notes of the text (document order) whose fret/string are still the ones read. */
  function findMarks(doc: string, map: Map<string, NoteConfidence>): Mark[] {
    const marks: Mark[] = []
    if (!map.size) return marks
    let offset = 0
    for (const line of doc.split('\n')) {
      const lineStart = offset
      offset += line.length + 1
      const m = line.match(/^(bar\s+(\d+):)(.*)$/)
      if (!m) continue
      const bar = Number(m[2])
      const bodyStart = lineStart + m[1].length
      const note = (text: string, start: number, ev: number, k: number) => {
        const nm = text.match(/^\(?(\d+)\)?\/(\d+)$/)
        const c = map.get(`${bar}:${ev}:${k}`)
        if (nm && c && c.fret === Number(nm[1]) && c.string === Number(nm[2]))
          marks.push({ from: bodyStart + start, to: bodyStart + start + text.length, confidence: c.confidence })
      }
      let ev = 0
      for (const t of tokens(m[3])) {
        if (t.text === '|:' || t.text.startsWith(':|') || t.text.startsWith('@')) continue
        if (t.text.startsWith('(') && t.text.endsWith(')') && t.text.includes(' ')) {
          let p = t.start + 1
          t.text
            .slice(1, -1)
            .split(' ')
            .forEach((n, k) => {
              note(n, p, ev, k)
              p += n.length + 1
            })
        } else note(t.text, t.start, ev, 0)
        ev++
      }
    }
    return marks
  }
  const refreshUncertain = StateEffect.define<null>()
  function uncertainDecorations(doc: Text): DecorationSet {
    const b = new RangeSetBuilder<Decoration>()
    for (const m of findMarks(doc.toString(), uncertainNow))
      b.add(
        m.from,
        m.to,
        Decoration.mark({ class: 'cm-uncertain', attributes: { title: `OCR confidence ${Math.round(m.confidence * 100)}%: check this note` } }),
      )
    return b.finish()
  }
  const uncertainField = StateField.define<DecorationSet>({
    create: (state) => uncertainDecorations(state.doc),
    update(deco, tr) {
      if (tr.docChanged || tr.effects.some((e) => e.is(refreshUncertain))) return uncertainDecorations(tr.state.doc)
      return deco
    },
    provide: (f) => EditorView.decorations.from(f),
  })
  const toCheck = $derived(findMarks(text, uncertain).sort((a, b) => a.confidence - b.confidence || a.from - b.from))

  // select the uncertain notes one by one, least confident first
  let checkIndex = 0
  function nextToCheck() {
    if (!view || !toCheck.length) return
    const m = toCheck[checkIndex % toCheck.length]
    checkIndex = (checkIndex + 1) % toCheck.length
    view.dispatch({ selection: { anchor: m.from, head: m.to }, scrollIntoView: true })
    view.focus()
  }

  // CodeMirror, created once; it reports edits back into `text`
  let host: HTMLDivElement | undefined = $state()
  let view: EditorView | undefined
  $effect(() => {
    const bar = current
    view?.dispatch({ effects: setPlaying.of(bar) })
  })
  $effect(() => {
    uncertainNow = uncertain
    untrack(() => view?.dispatch({ effects: refreshUncertain.of(null) }))
  })
  onMount(() => {
    view = new EditorView({
      parent: host!,
      state: EditorState.create({
        doc: text,
        extensions: [
          lineNumbers(),
          foldGutter({ openText: '▾', closedText: '▸' }),
          highlightActiveLineGutter(),
          highlightActiveLine(),
          highlightSpecialChars(),
          drawSelection(),
          history(),
          closeBrackets(),
          bracketMatching(),
          highlightSelectionMatches(),
          tabLanguage,
          tabHighlight,
          tabFolding,
          linter((v) => lintTab(v.state.doc), { delay: 300 }),
          lintGutter(),
          autocompletion({ override: [chordCompletions] }),
          keymap.of([...closeBracketsKeymap, ...defaultKeymap, ...searchKeymap, ...historyKeymap, ...foldKeymap, ...completionKeymap, ...lintKeymap]),
          EditorView.contentAttributes.of({ spellcheck: 'false', 'aria-label': 'tab.txt' }),
          theme,
          playing,
          uncertainField,
          seekOnLabel,
          EditorView.updateListener.of((u) => {
            if (u.docChanged) text = u.state.doc.toString()
          }),
        ],
      }),
    })
    view.dispatch({ effects: setPlaying.of(untrack(() => current)) })
    return () => {
      view?.destroy()
      view = undefined
    }
  })

  const theme = EditorView.theme(
    {
      '&': { height: '100%', color: '#e7e5e4', backgroundColor: 'transparent', fontSize: '13px' },
      '&.cm-focused': { outline: 'none' },
      '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.5rem' },
      '.cm-content': { padding: '0.75rem 0', caretColor: '#fcd34d' },
      '.cm-cursor, .cm-dropCursor': { borderLeftColor: '#fcd34d' },
      '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection':
        { backgroundColor: 'rgb(251 191 36 / 0.3)' },
      '.cm-activeLine': { backgroundColor: 'rgb(255 255 255 / 0.03)' },
      '.cm-line.cm-playing-bar': { backgroundColor: 'rgb(251 191 36 / 0.18)', boxShadow: 'inset 3px 0 0 #fbbf24' },
      '.cm-uncertain': {
        textDecoration: 'underline wavy #fb923c',
        textUnderlineOffset: '4px',
        backgroundColor: 'rgb(251 146 60 / 0.1)',
      },
      '.cm-selectionMatch': { backgroundColor: 'rgb(255 255 255 / 0.08)' },
      '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': { backgroundColor: 'rgb(125 211 252 / 0.2)', color: 'inherit' },
      '.cm-gutters': { backgroundColor: 'transparent', color: '#57534e', border: 'none' },
      '.cm-activeLineGutter': { backgroundColor: 'transparent', color: '#a8a29e' },
      '.cm-foldGutter .cm-gutterElement': { cursor: 'pointer', padding: '0 4px' },
      '.cm-foldPlaceholder': { backgroundColor: 'rgb(255 255 255 / 0.08)', border: 'none', color: '#a8a29e', padding: '0 6px' },
      '.cm-tooltip': { backgroundColor: '#1c1917', border: '1px solid rgb(255 255 255 / 0.1)', borderRadius: '0.5rem', color: '#e7e5e4' },
      '.cm-tooltip-autocomplete > ul > li[aria-selected]': { backgroundColor: 'rgb(251 191 36 / 0.25)', color: '#fef3c7' },
      '.cm-completionDetail': { color: '#78716c', marginLeft: '0.5em' },
      '.cm-diagnostic': { padding: '4px 8px' },
      '.cm-diagnostic-error': { borderLeftColor: '#fb7185' },
      '.cm-diagnostic-warning': { borderLeftColor: '#fbbf24' },
      '.cm-panels': { backgroundColor: '#1c1917', color: '#e7e5e4' },
      '.cm-panels.cm-panels-bottom': { borderTop: '1px solid rgb(255 255 255 / 0.1)' },
      '.cm-textfield': { backgroundColor: 'rgb(0 0 0 / 0.3)', border: '1px solid rgb(255 255 255 / 0.1)', borderRadius: '0.25rem' },
      '.cm-button': { backgroundImage: 'none', backgroundColor: 'rgb(255 255 255 / 0.05)', border: '1px solid rgb(255 255 255 / 0.1)', borderRadius: '0.25rem', color: 'inherit' },
      '.cm-searchMatch': { backgroundColor: 'rgb(251 191 36 / 0.2)' },
      '.cm-searchMatch-selected': { backgroundColor: 'rgb(251 191 36 / 0.4)' },
    },
    { dark: true },
  )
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
        <code class="text-orange-200 underline decoration-orange-400 decoration-wavy underline-offset-4">7/3</code> uncertain read, check it against the video ·
        click a <code>bar 12:</code> label to play the video from there ·
        type <code class="text-fuchsia-300">@</code> to complete chord names · fold sections in the gutter (⌘⌥[ / ⌘⌥])
      </div>
    {/if}
    <div bind:this={host} class="min-h-0 flex-1 overflow-hidden"></div>
    {#if error}
      <pre class="max-h-40 overflow-auto border-t border-rose-500/30 bg-rose-500/10 px-4 py-2 text-xs whitespace-pre-wrap text-rose-200">{error}</pre>
    {/if}
  </div>

  <div class="flex h-[80vh] flex-col gap-4">
    <div class="shrink-0"><VideoPlayer id={song.id} {player} /></div>
    <div class="min-h-0 flex-1 overflow-y-auto rounded-2xl pr-1 transition {status === 'rendering' ? 'opacity-60' : ''}">
      <SheetPreview song={song.id} pages={preview} {version} compact />
    </div>
  </div>
</div>
