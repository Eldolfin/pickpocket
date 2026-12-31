<script lang="ts">
  import { Check, ChevronLeft, ChevronRight, CircleHelp, Eye, Image, Loader2, ScanSearch, TriangleAlert, X } from 'lucide-svelte'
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
  import { registerActions } from './actions.svelte'
  import { playBar, playBarAtCursor } from './barplay'
  import { api, file, type NoteConfidence, type SongDetail } from './api'
  import Fretboard from './Fretboard.svelte'
  import { player as synth } from './playback.svelte'
  import { atVideo, barAt, barStart, slotAt, timingAt, type YouTubePlayer } from './player.svelte'
  import ReviewPanel from './ReviewPanel.svelte'
  import SheetPreview from './SheetPreview.svelte'
  import { go } from './state.svelte'
  import TabPlayer from './TabPlayer.svelte'
  import { chordCompletions, lintTab, tabFolding, tabHighlight, tabLanguage } from './tablang'
  import VideoPlayer from './VideoPlayer.svelte'

  let {
    song,
    page = null,
    player,
    onSaved,
  }: { song: SongDetail; page?: number | null; player: YouTubePlayer; onSaved: () => void } = $props()

  // the editor owns the text from here on (the parent reloads `song` after each render)
  let text = $state(untrack(() => song.tab))
  let saved = $state(untrack(() => song.tab))
  let status = $state<'idle' | 'rendering' | 'ok' | 'error'>('idle')
  let error = $state<string | null>(null)
  let version = $state(Date.now())
  let preview = $state(untrack(() => song.preview))
  let help = $state(false)
  // digits corrected by hand in the last save, kept to improve later OCR runs
  let learned = $state(0)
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
    learned = res.learned?.added ?? 0
    status = res.error ? 'error' : 'ok'
    if (!res.error) preview = res.preview
    version = Date.now()
    if (!res.error) onSaved()
  }

  $effect(() =>
    registerActions([
      {
        id: 'editor.render',
        group: 'Editor',
        label: 'Render the sheet now',
        keys: ['Mod+s'],
        inInputs: true,
        run: () => {
          clearTimeout(timer)
          render()
        },
      },
      {
        id: 'editor.review',
        group: 'Editor',
        label: 'Next uncertain note',
        keys: ['Alt+n'],
        inInputs: true,
        run: () => (reviewing ? moveReview(1) : openReview()),
      },
      {
        // also handled by the editor's own keymap (barplay.ts) while it has focus
        id: 'editor.playBar',
        group: 'Editor',
        label: 'Play the bar under the cursor',
        keys: ['Mod+Enter'],
        inInputs: true,
        enabled: () => view != null,
        run: () => view && playBarAtCursor(view),
      },
    ]),
  )

  // video sync: the bar being played is highlighted, a click on a `bar N:` label plays it
  const timings = $derived(song.timings ?? [])
  const playingBar = atVideo(() => player, (t) => barAt(timings, t))
  const current = $derived(playingBar.current)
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

  // notes the OCR was unsure about (and not edited or checked since): wavy underline
  let accepted = $state(new Set<string>()) // checked in this session (saved in confidence.json too)
  const uncertain = $derived.by(() => {
    const c = song.confidence
    const m = new Map<string, NoteConfidence>()
    for (const n of c?.notes ?? []) {
      const key = `${n.bar}:${n.event}:${n.note}`
      if (n.confidence < c!.threshold && !n.checked && !accepted.has(key)) m.set(key, n)
    }
    return m
  })
  let uncertainNow = untrack(() => uncertain) // read by the CodeMirror field

  // bar content tokens, like `Tokens` in crates/vtt-model/src/tabtext.rs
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

  type Mark = { from: number; to: number; confidence: number; key: string; token: string; n: NoteConfidence }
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
        const nm = text.match(/^\(?(\d+|x)\)?\/(\d+)$/)
        const key = `${bar}:${ev}:${k}`
        const c = map.get(key)
        const dead = nm?.[1] === 'x'
        if (nm && c && !!c.dead === dead && c.fret === (dead ? 0 : Number(nm[1])) && c.string === Number(nm[2]))
          marks.push({ from: bodyStart + start, to: bodyStart + start + text.length, confidence: c.confidence, key, token: text, n: c })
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

  // review mode: the uncertain notes one by one, least confident first (ReviewPanel)
  let reviewing = $state(false)
  let reviewKey = $state<string | null>(null)
  const reviewIndex = $derived(toCheck.findIndex((m) => m.key === reviewKey))
  const reviewed = $derived(reviewIndex >= 0 ? toCheck[reviewIndex] : null)
  function showReview(i: number) {
    reviewing = true
    const n = toCheck.length
    const m = n ? toCheck[((i % n) + n) % n] : null
    reviewKey = m?.key ?? null
    if (m && view) view.dispatch({ selection: { anchor: m.from, head: m.to }, effects: EditorView.scrollIntoView(m.from, { y: 'center' }) })
  }
  const openReview = () => showReview(Math.max(reviewIndex, 0))
  const moveReview = (step: number) => showReview(reviewIndex < 0 ? 0 : reviewIndex + step)
  function acceptReviewed() {
    const m = reviewed
    if (!m) return
    const i = reviewIndex
    accepted = new Set(accepted).add(m.key)
    api.checkNote(song.id, m.n).catch(() => {}) // still accepted in this session if saving fails
    showReview(i) // the next one took its place
  }
  function fixReviewed(token: string) {
    const m = reviewed
    if (!m || !view) return
    const i = reviewIndex
    view.dispatch({ changes: { from: m.from, to: m.to, insert: token } }) // no longer the note read: unmarked
    showReview(i)
  }
  function playReviewed() {
    const t = reviewed ? barStart(timings, reviewed.n.bar) : null
    if (t != null) player.seek(t)
  }

  // a page strip pinned above the text (opened from the Pages view), its bars highlighted
  const pos = $derived(page == null ? -1 : song.page_list.findIndex((p) => p.index === page))
  const pinned = $derived(pos >= 0 ? song.page_list[pos] : null)
  let showRead = $state(true)
  const openPage = (index: number | null) => go(`#/song/${song.id}/edit${index == null ? '' : `/${index}`}`)
  const setPinned = StateEffect.define<number[]>()
  const pinnedLine = Decoration.line({ class: 'cm-pinned-bar' })
  function pinnedDecorations(doc: Text, bars: Set<number>): DecorationSet {
    const b = new RangeSetBuilder<Decoration>()
    if (bars.size)
      for (let i = 1; i <= doc.lines; i++) {
        const line = doc.line(i)
        const m = line.text.match(BAR_LABEL)
        if (m && bars.has(Number(m[1]))) b.add(line.from, line.from, pinnedLine)
      }
    return b.finish()
  }
  const pinnedField = StateField.define<{ bars: Set<number>; deco: DecorationSet }>({
    create: () => ({ bars: new Set(), deco: Decoration.none }),
    update(value, tr) {
      let bars = value.bars
      for (const e of tr.effects) if (e.is(setPinned)) bars = new Set(e.value)
      if (bars === value.bars && !tr.docChanged) return value
      return { bars, deco: pinnedDecorations(tr.state.doc, bars) }
    },
    provide: (f) => EditorView.decorations.from(f, (v) => v.deco),
  })
  // highlight the page's bars and put the caret on the first one (only when the page changes)
  function showPinned() {
    if (!view) return
    const bars = pinned?.bars ?? []
    const want = new Set(bars)
    const doc = view.state.doc
    let first: number | null = null
    for (let i = 1; i <= doc.lines && first == null; i++) {
      const line = doc.line(i)
      const m = line.text.match(BAR_LABEL)
      if (m && want.has(Number(m[1]))) first = line.from
    }
    view.dispatch({
      effects: [setPinned.of(bars), ...(first != null ? [EditorView.scrollIntoView(first, { y: 'start', yMargin: 48 })] : [])],
      ...(first != null ? { selection: { anchor: first } } : {}),
    })
    if (first != null) view.focus()
  }

  // tab playback (synth), or the video when it's what plays: the line and the slot being
  // played are outlined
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
  /** The slot the video plays at `t`, by its note timings, in the text loaded in the synth. */
  function videoCursor(t: number): SynthCursor {
    const hit = timingAt(timings, t)
    const bar = hit && synth.score.bars.find((b) => b.number === hit.bar)
    if (!hit || !bar) return null
    const slot = bar.slots[slotAt(hit, bar.slots.length, t)]
    return { line: bar.line, start: slot.start, end: slot.end }
  }
  const sameCursor = (a: SynthCursor, b: SynthCursor) => a === b || (a != null && b != null && a.line === b.line && a.start === b.start && a.end === b.end)
  const videoAt = atVideo(() => player, videoCursor, sameCursor)
  let lastCursor: SynthCursor = null
  const synthCursor = $derived.by((): SynthCursor => {
    let c: SynthCursor = null
    if (synth.playing || (!player.playing && synth.current)) {
      const slot = synth.current
      const bar = slot ? synth.score.bars[slot.bar] : null
      c = slot && bar ? { line: bar.line, start: slot.start, end: slot.end } : null
    } else if (player.playing) c = videoAt.current
    // the same cursor: no new decorations
    if (sameCursor(c, lastCursor)) return lastCursor
    return (lastCursor = c)
  })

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
  $effect(() => {
    const c = synthCursor
    const follow = synth.playing
    if (!view) return
    const effects: StateEffect<unknown>[] = [setSynth.of(c)]
    if (c && follow && c.line + 1 <= view.state.doc.lines)
      effects.push(EditorView.scrollIntoView(view.state.doc.line(c.line + 1).from, { y: 'nearest', yMargin: 48 }))
    view.dispatch({ effects })
  })
  let shownPage: number | null | undefined
  $effect(() => {
    // after the first run (done in onMount), re-run when navigating between pinned pages
    const p = page
    if (view && shownPage !== undefined && p !== shownPage) untrack(showPinned)
    shownPage = p
  })
  onMount(() => {
    view = new EditorView({
      parent: host!,
      state: EditorState.create({
        doc: text,
        extensions: [
          lineNumbers(),
          playBar(),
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
          pinnedField,
          seekOnLabel,
          synthField,
          EditorView.updateListener.of((u) => {
            if (u.docChanged) text = u.state.doc.toString()
          }),
        ],
      }),
    })
    view.dispatch({ effects: setPlaying.of(untrack(() => current)) })
    untrack(showPinned)
    return () => {
      view?.destroy()
      view = undefined
    }
  })

  const theme = EditorView.theme(
    {
      '&': { height: '100%', color: 'var(--color-fg)', backgroundColor: 'transparent', fontSize: 'inherit' },
      '&.cm-focused': { outline: 'none' },
      '.cm-scroller': { fontFamily: 'var(--font-mono)', lineHeight: '1.5rem' },
      '.cm-content': { padding: '0.75rem 0', caretColor: 'var(--color-accent)' },
      '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--color-accent)' },
      '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground, .cm-selectionBackground, .cm-content ::selection':
        { backgroundColor: 'color-mix(in oklab, var(--color-accent) 30%, transparent)' },
      '.cm-activeLine': { backgroundColor: 'color-mix(in oklab, var(--color-fg) 3%, transparent)' },
      '.cm-line.cm-playing-bar': { backgroundColor: 'color-mix(in oklab, var(--color-accent) 12%, transparent)', boxShadow: 'inset 2px 0 0 var(--color-accent)' },
      '.cm-uncertain': { textDecoration: 'underline wavy var(--color-accent)', textUnderlineOffset: '4px' },
      '.cm-line.cm-pinned-bar': { backgroundColor: 'color-mix(in oklab, var(--color-fg) 6%, transparent)' },
      '.cm-line.cm-synth-line': { backgroundColor: 'color-mix(in oklab, var(--color-accent) 6%, transparent)' },
      '.cm-synth-note': { backgroundColor: 'color-mix(in oklab, var(--color-accent) 25%, transparent)', outline: '1px solid color-mix(in oklab, var(--color-accent) 60%, transparent)', borderRadius: '2px', color: 'var(--color-fg)' },
      '.cm-selectionMatch': { backgroundColor: 'color-mix(in oklab, var(--color-fg) 8%, transparent)' },
      '.cm-matchingBracket, &.cm-focused .cm-matchingBracket': { backgroundColor: 'rgb(125 211 252 / 0.2)', color: 'inherit' },
      '.cm-gutters': { backgroundColor: 'transparent', color: 'var(--syntax-dim)', border: 'none' },
      '.cm-activeLineGutter': { backgroundColor: 'transparent', color: 'var(--color-fg-2)' },
      '.cm-foldGutter .cm-gutterElement': { cursor: 'pointer', padding: '0 4px' },
      '.cm-foldPlaceholder': { backgroundColor: 'color-mix(in oklab, var(--color-fg) 8%, transparent)', border: 'none', color: 'var(--color-fg-2)', padding: '0 6px' },
      '.cm-tooltip': { backgroundColor: 'var(--color-raised)', border: '1px solid color-mix(in oklab, var(--color-fg) 8%, transparent)', borderRadius: '0.5rem', color: 'var(--color-fg)' },
      '.cm-tooltip-autocomplete > ul > li[aria-selected]': { backgroundColor: 'color-mix(in oklab, var(--color-fg) 8%, transparent)', color: 'var(--color-fg)' },
      '.cm-completionDetail': { color: 'var(--color-fg-3)', marginLeft: '0.5em' },
      '.cm-diagnostic': { padding: '4px 8px' },
      '.cm-diagnostic-error': { borderLeftColor: 'var(--color-negative)' },
      '.cm-diagnostic-warning': { borderLeftColor: 'var(--color-accent)' },
      '.cm-panels': { backgroundColor: 'var(--color-surface)', color: 'var(--color-fg)' },
      '.cm-panels.cm-panels-bottom': { borderTop: '1px solid color-mix(in oklab, var(--color-fg) 8%, transparent)' },
      '.cm-textfield': { backgroundColor: 'var(--color-ink)', border: '1px solid color-mix(in oklab, var(--color-fg) 8%, transparent)', borderRadius: '0.375rem' },
      '.cm-button': { backgroundImage: 'none', backgroundColor: 'var(--color-raised)', border: '1px solid color-mix(in oklab, var(--color-fg) 8%, transparent)', borderRadius: '0.375rem', color: 'inherit' },
      '.cm-searchMatch': { backgroundColor: 'color-mix(in oklab, var(--color-accent) 20%, transparent)' },
      '.cm-searchMatch-selected': { backgroundColor: 'color-mix(in oklab, var(--color-accent) 40%, transparent)' },
    },
    { dark: true },
  )
</script>

<div class="mb-4"><TabPlayer {text} /></div>

<div class="grid gap-4 lg:grid-cols-2">
  <div class="panel flex h-[65dvh] flex-col overflow-hidden lg:h-[80vh]">
    <div class="flex h-10 items-center gap-3 border-b border-fg/8 px-4 text-xs text-fg-3">
      <span class="font-mono text-fg-2">tab.txt</span>
      {#if status === 'rendering'}<span class="inline-flex items-center gap-1.5 text-fg-2"><Loader2 size={12} class="animate-spin" /> Rendering</span>
      {:else if dirty}<span class="inline-flex items-center gap-1.5"><span class="size-1.5 rounded-full bg-accent"></span> Edited</span>
      {:else if status === 'ok'}<span class="inline-flex items-center gap-1.5"><Check size={12} class="text-positive" /> Rendered</span>
        {#if learned}<span title="Corrected digits are kept as samples for the OCR of later videos">{learned} {learned === 1 ? 'fix' : 'fixes'} learned</span>{/if}
      {:else if status === 'error'}<span class="inline-flex items-center gap-1.5 text-negative"><TriangleAlert size={12} /> Error</span>{/if}
      <span class="ml-auto hidden items-center gap-1.5 sm:inline-flex"><kbd class="kbd">⌘S</kbd> render now</span>
      {#if toCheck.length}
        <button
          class="inline-flex h-7 items-center gap-1.5 rounded-md px-2 text-accent pointer-coarse:h-10 max-sm:ml-auto transition-colors duration-150 ease-out hover:bg-raised hover:text-accent-hover"
          onclick={openReview}
          title="Notes the OCR was unsure about (wavy underline): review them one by one, least sure first (⌥N)"
        >
          <ScanSearch size={14} />
          {toCheck.length} to check
        </button>
      {/if}
      <button class="grid size-7 place-items-center rounded-md pointer-coarse:size-10 {toCheck.length ? '' : 'max-sm:ml-auto'} transition-colors duration-150 ease-out hover:bg-raised hover:text-fg {help ? 'text-fg' : ''}" onclick={() => (help = !help)} aria-label="Syntax help" aria-expanded={help}><CircleHelp size={16} /></button>
    </div>
    {#if help}
      <div class="border-b border-fg/8 bg-ink px-4 py-3 text-xs leading-5 text-fg-2">
        <code class="text-accent">== Verse</code> section ·
        <code>bar 12:</code> one bar per line, blank line = new tab line ·
        <code>3/2</code> fret 3 on string 2 (1 = high e) ·
        <code>(0/5 2/4)</code> played together ·
        <code class="text-fg-3">(7)/3</code> tied ·
        <code>x/5</code> dead note ·
        <code>1/3<span class="text-(--syntax-technique)">s</span> 4/3</code> slide (<code class="text-(--syntax-technique)">S</code> shift slide, <code class="text-(--syntax-technique)">h</code> hammer-on, <code class="text-(--syntax-technique)">p</code> pull-off) to the next note on the string ·
        <code class="text-(--syntax-chord)">@Am</code> chord name ·
        <code class="text-(--syntax-repeat)">|:</code> … <code class="text-(--syntax-repeat)">:|x2</code> repeat ·
        <code class="underline decoration-accent decoration-wavy underline-offset-4">7/3</code> uncertain read, check it against the video (<kbd class="kbd">⌥N</kbd> reviews them one by one) ·
        click a <code>bar 12:</code> label to play the video from there ·
        <kbd class="kbd">⌘↵</kbd> or the play button in the gutter plays the bar under the cursor on the synth ·
        type <code class="text-(--syntax-chord)">@</code> to complete chord names · fold sections in the gutter (<kbd class="kbd">⌘⌥[</kbd> / <kbd class="kbd">⌘⌥]</kbd>)
      </div>
    {/if}
    {#if reviewing}
      <ReviewPanel
        {song}
        note={reviewed}
        index={reviewIndex}
        total={toCheck.length}
        onAccept={acceptReviewed}
        onFix={fixReviewed}
        onMove={moveReview}
        onPlay={reviewed && barStart(timings, reviewed.n.bar) != null ? playReviewed : null}
        onClose={() => {
          reviewing = false
          view?.focus()
        }}
      />
    {/if}
    {#if pinned}
      <div class="border-b border-fg/8">
        <div class="flex min-h-10 flex-wrap items-center gap-x-3 gap-y-1 px-4 py-1 text-xs text-fg-3">
          <span class="text-fg-2">Page {pinned.index + 1}</span>
          {#if pinned.bars?.length}
            <span class="font-mono tabular-nums">bars {pinned.bars[0]}–{pinned.bars[pinned.bars.length - 1]}</span>
          {:else}
            <span>Bar numbers unknown, re-run the video to jump to them</span>
          {/if}
          <div class="ml-auto flex items-center gap-1">
            <button class="grid size-7 place-items-center rounded-md pointer-coarse:size-10 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40 {showRead ? 'bg-raised text-fg' : ''}" aria-pressed={showRead} onclick={() => (showRead = true)} title="What was read" aria-label="What was read"><Eye size={16} /></button>
            <button class="grid size-7 place-items-center rounded-md pointer-coarse:size-10 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40 {!showRead ? 'bg-raised text-fg' : ''}" aria-pressed={!showRead} onclick={() => (showRead = false)} title="Video frame" aria-label="Video frame"><Image size={16} /></button>
            <button class="grid size-7 place-items-center rounded-md pointer-coarse:size-10 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40" disabled={pos <= 0} onclick={() => openPage(song.page_list[pos - 1].index)} title="Previous page" aria-label="Previous page"><ChevronLeft size={16} /></button>
            <button class="grid size-7 place-items-center rounded-md pointer-coarse:size-10 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40" disabled={pos >= song.page_list.length - 1} onclick={() => openPage(song.page_list[pos + 1].index)} title="Next page" aria-label="Next page"><ChevronRight size={16} /></button>
            <button class="grid size-7 place-items-center rounded-md pointer-coarse:size-10 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40" onclick={() => openPage(null)} title="Unpin the page" aria-label="Unpin the page"><X size={16} /></button>
          </div>
        </div>
        <img src={file(song.id, showRead ? pinned.ocr : pinned.image)} alt={`page ${pinned.index + 1}`} class="max-h-[30vh] w-full bg-white object-contain" />
      </div>
    {/if}
    <!-- 16px on phones: smaller inputs make iOS zoom in on focus -->
    <div bind:this={host} class="min-h-0 flex-1 overflow-hidden bg-ink text-base sm:text-[13px]"></div>
    {#if error}
      <pre class="max-h-40 overflow-auto border-t border-negative/30 bg-negative/10 px-4 py-2 text-xs whitespace-pre-wrap text-fg">{error}</pre>
    {/if}
  </div>

  <div class="flex flex-col gap-4 lg:h-[80vh]">
    <div class="shrink-0"><VideoPlayer id={song.id} {player} /></div>
    <div class="shrink-0"><Fretboard {timings} video={player} tuning={song.tuning} capo={song.capo} /></div>
    <div class="min-h-0 flex-1 overflow-y-auto rounded-2xl pr-1 transition-opacity duration-300 ease-out {status === 'rendering' ? 'opacity-60' : ''}">
      <SheetPreview song={song.id} pages={preview} {version} compact />
    </div>
  </div>
</div>
