<script lang="ts">
  import { Check, CircleHelp, Loader2, TriangleAlert } from 'lucide-svelte'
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
  import { api, type SongDetail } from './api'
  import { player as synth } from './playback.svelte'
  import { barAt, barStart, type YouTubePlayer } from './player.svelte'
  import SheetPreview from './SheetPreview.svelte'
  import TabPlayer from './TabPlayer.svelte'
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

  // tab playback (synth): the line and the slot being played are outlined
  type SynthCursor = { line: number; start: number; end: number } | null
  const setSynth = StateEffect.define<SynthCursor>()
  const synthLine = Decoration.line({ class: 'cm-synth-line' })
  const synthNote = Decoration.mark({ class: 'cm-synth-note' })
  const synthField = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update(deco, tr) {
      for (const e of tr.effects) {
        if (!e.is(setSynth)) continue
        const c = e.value
        if (!c || c.line + 1 > tr.state.doc.lines) return Decoration.none
        const line = tr.state.doc.line(c.line + 1)
        const ranges = [synthLine.range(line.from)]
        if (c.start >= 0 && c.end > c.start && c.end <= line.length) ranges.push(synthNote.range(line.from + c.start, line.from + c.end))
        return Decoration.set(ranges, true)
      }
      return deco.map(tr.changes)
    },
    provide: (f) => EditorView.decorations.from(f),
  })
  const synthCursor = $derived.by((): SynthCursor => {
    const slot = synth.current
    const bar = slot ? synth.score.bars[slot.bar] : null
    return slot && bar ? { line: bar.line, start: slot.start, end: slot.end } : null
  })

  // CodeMirror, created once; it reports edits back into `text`
  let host: HTMLDivElement | undefined = $state()
  let view: EditorView | undefined
  $effect(() => {
    const bar = current
    view?.dispatch({ effects: setPlaying.of(bar) })
  })
  $effect(() => {
    const c = synthCursor
    const follow = synth.playing
    if (!view) return
    const effects: StateEffect<unknown>[] = [setSynth.of(c)]
    if (c && follow && c.line + 1 <= view.state.doc.lines)
      effects.push(EditorView.scrollIntoView(view.state.doc.line(c.line + 1).from, { y: 'nearest', yMargin: 48 }))
    view.dispatch({ effects })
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
          seekOnLabel,
          synthField,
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
      '.cm-line.cm-synth-line': { backgroundColor: 'rgb(251 191 36 / 0.08)' },
      '.cm-synth-note': { backgroundColor: 'rgb(251 191 36 / 0.3)', outline: '1px solid rgb(251 191 36 / 0.7)', borderRadius: '2px', color: '#fffbeb' },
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

<div class="mb-4"><TabPlayer {text} /></div>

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
        <code class="text-sky-300">|:</code> … <code class="text-sky-300">:|x2</code> repeat ·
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
