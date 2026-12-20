// CodeMirror extension: hear one bar of the tab through the synth (playback.svelte.ts), to
// check a correction by ear. A play button in the gutter of every `bar N:` line, and
// Mod-Enter plays the bar under the cursor (pressed again while it plays: stop).

import { Prec, type Extension } from '@codemirror/state'
import { EditorView, gutter, GutterMarker, keymap } from '@codemirror/view'
import { player } from './playback.svelte'

const BAR_LINE = /^\s*bar\s+\d+:/

export const PLAY_BAR_KEY = 'Mod-Enter'

/** Play (or stop, if it's the one playing on its own) the bar on the given line of the doc. */
function playLine(view: EditorView, line: number): boolean {
  const doc = view.state.doc
  if (line < 1 || line > doc.lines || !BAR_LINE.test(doc.line(line).text)) return false
  // the player parses the text after an effect: make sure it has this exact text
  player.load(doc.toString())
  const bar = player.score.bars.findIndex((b) => b.line === line - 1)
  if (bar < 0) return false
  if (player.soloBar === bar) player.stop()
  else player.playBar(bar)
  return true
}

class PlayMarker extends GutterMarker {
  toDOM() {
    const el = document.createElement('span')
    el.className = 'cm-play-bar'
    el.title = 'Play this bar (⌘↵)'
    el.setAttribute('aria-hidden', 'true')
    el.innerHTML =
      '<svg viewBox="0 0 24 24" width="10" height="10" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linejoin="round"><polygon points="6 3 20 12 6 21 6 3"/></svg>'
    return el
  }
}
const marker = new PlayMarker()

const playGutter = gutter({
  class: 'cm-play-gutter',
  lineMarker: (view, line) => (BAR_LINE.test(view.state.doc.sliceString(line.from, line.to)) ? marker : null),
  lineMarkerChange: (u) => u.docChanged,
  domEventHandlers: {
    mousedown(view, line, e) {
      if (!(e.target as HTMLElement).closest('.cm-play-bar')) return false
      e.preventDefault()
      return playLine(view, view.state.doc.lineAt(line.from).number)
    },
  },
})

/** Play (or stop) the bar under the cursor. */
export function playBarAtCursor(view: EditorView): boolean {
  return playLine(view, view.state.doc.lineAt(view.state.selection.main.head).number)
}

const playKeymap = Prec.high(
  keymap.of([
    {
      key: PLAY_BAR_KEY,
      preventDefault: true,
      run: playBarAtCursor,
    },
  ]),
)

const playTheme = EditorView.theme({
  '.cm-play-gutter .cm-gutterElement': { display: 'flex', alignItems: 'center', justifyContent: 'center', padding: '0 2px 0 6px' },
  '.cm-play-bar': {
    display: 'grid',
    placeItems: 'center',
    width: '16px',
    height: '16px',
    borderRadius: '4px',
    cursor: 'pointer',
    color: 'var(--syntax-dim)',
    opacity: '0',
    transition: 'opacity 150ms ease-out, color 150ms ease-out, background-color 150ms ease-out',
  },
  '.cm-gutters:hover .cm-play-bar, .cm-activeLineGutter .cm-play-bar': { opacity: '1' },
  '.cm-play-bar:hover': { color: 'var(--color-accent)', backgroundColor: 'color-mix(in oklab, var(--color-fg) 8%, transparent)' },
  '@media (pointer: coarse)': { '.cm-play-bar': { opacity: '1' } },
})

/** The gutter play buttons, the shortcut and their style. */
export function playBar(): Extension {
  return [playGutter, playKeymap, playTheme]
}
