// The app's actions, in one registry: keyboard shortcuts, the shortcuts overlay and the
// command palette (⌘K) read from it. Components register the actions that make sense
// while they're shown and unregister them when they go away:
//
//   $effect(() => registerActions([{ id: 'video.toggle', label: 'Play / pause', keys: ['Space'], run }]))
//
// Keys: a `KeyboardEvent.key` (`'l'`, `'?'`, `'ArrowLeft'`) or `'Space'`, optionally after
// `Mod+` (⌘ or Ctrl), `Alt+` and `Shift+`. Letters ignore case but not Shift; for symbols
// (`?`, `+`) Shift is part of the key, so it's ignored.

import { untrack } from 'svelte'

/** One of the things an action picks from in the palette (a song, a section…). */
export type Choice = {
  id: string
  label: string
  /** Shown next to the label, also searched. */
  hint?: string
  /** More words it's found by. */
  keywords?: string
  run: () => void
}

export type Action = {
  id: string
  label: string
  /** Heading it's listed under in the overlay. */
  group: string
  /** Shortcuts, the first one is the one shown in tooltips. */
  keys: string[]
  run: () => void
  /** Whether it can run right now (default: yes). */
  enabled?: () => boolean
  /** Also works while typing in a text field (for Mod/Alt shortcuts). */
  inInputs?: boolean
  /** More words the palette finds it by. */
  keywords?: string
  /**
   * What it picks from, given what's typed: the palette lists these (picking the action opens
   * them, and they're also found from the top level). `run` should then `openPalette(id)`.
   */
  choices?: (query: string) => Choice[]
  /** Palette input placeholder while picking one of its choices. */
  placeholder?: string
}

let registered = $state.raw<Action[]>([])

/** The registered actions, in registration order. */
export const actions = {
  get all() {
    return registered
  },
}

/** Add actions (replacing ones with the same id). Returns a function removing them. */
export function registerActions(list: Action[]): () => void {
  const ids = new Set(list.map((a) => a.id))
  // untracked: called from effects, which mustn't depend on the list they change
  untrack(() => (registered = [...registered.filter((a) => !ids.has(a.id)), ...list]))
  return () => {
    registered = registered.filter((a) => !list.includes(a))
  }
}

/** The command palette: open, and the action whose choices it shows (null: all actions). */
export const palette = $state({ open: false, action: null as string | null })

export function openPalette(action: string | null = null) {
  palette.action = action
  palette.open = true
}

export function runAction(id: string): boolean {
  const a = registered.find((a) => a.id === id)
  if (!a || (a.enabled && !a.enabled())) return false
  a.run()
  return true
}

const isMac = /Mac|iPhone|iPad/.test(navigator.platform)

type Spec = { mod: boolean; alt: boolean; shift: boolean; key: string }

function parse(spec: string): Spec {
  const parts = spec.split('+')
  // `+` itself, alone or after modifiers
  const key = parts[parts.length - 1] === '' ? '+' : parts[parts.length - 1]
  const mods = parts.slice(0, key === '+' && spec !== '+' ? -2 : -1)
  return { mod: mods.includes('Mod'), alt: mods.includes('Alt'), shift: mods.includes('Shift'), key: key === 'Space' ? ' ' : key }
}

function matches(spec: Spec, e: KeyboardEvent): boolean {
  if (spec.mod !== (e.metaKey || e.ctrlKey) || spec.alt !== e.altKey) return false
  const k = spec.key
  if (/^[a-z]$/i.test(k)) {
    if (spec.shift !== e.shiftKey) return false
    // with Alt, macOS types another character (⌥N is "˜"): go by the physical key then
    return e.key.toLowerCase() === k.toLowerCase() || (e.altKey && e.code === `Key${k.toUpperCase()}`)
  }
  if (k.length === 1 && k !== ' ') return e.key === k // symbols: Shift depends on the layout
  return spec.shift === e.shiftKey && e.key === k
}

const NAMES: Record<string, string> = {
  ' ': 'Space',
  ArrowLeft: '←',
  ArrowRight: '→',
  ArrowUp: '↑',
  ArrowDown: '↓',
  PageUp: 'PgUp',
  PageDown: 'PgDn',
  Escape: 'Esc',
}

/** How a key spec is shown, e.g. `⌘S`, `Ctrl+S`, `←`. */
export function keyLabel(spec: string): string {
  const s = parse(spec)
  const key = NAMES[s.key] ?? (s.key.length === 1 ? s.key.toUpperCase() : s.key)
  if (isMac) return `${s.mod ? '⌘' : ''}${s.alt ? '⌥' : ''}${s.shift ? '⇧' : ''}${key}`
  return [s.mod && 'Ctrl', s.alt && 'Alt', s.shift && 'Shift', key].filter(Boolean).join('+')
}

/** The first shortcut of an action, for tooltips (`"Play (Space)"`). */
export function shortcutHint(id: string): string {
  const k = registered.find((a) => a.id === id)?.keys[0]
  return k ? ` (${keyLabel(k)})` : ''
}

const typing = (t: HTMLElement) => t.closest('input, textarea, select, [contenteditable]:not([contenteditable="false"])') != null

/** Window keydown handler: runs the action bound to the key, if any. */
export function handleShortcut(e: KeyboardEvent) {
  if (e.defaultPrevented || e.isComposing) return
  const t = e.target instanceof HTMLElement ? e.target : null
  const inField = t != null && typing(t)
  // keep Space/Enter on a button focused from the keyboard pressing it (after a mouse
  // click the button keeps focus too, but then Space should still play/pause)
  if (t?.closest('button, a, [role="button"]') && (e.key === ' ' || e.key === 'Enter') && t.matches(':focus-visible')) return
  // the latest registered wins (a page's actions over the app's)
  for (const a of [...registered].reverse()) {
    if (inField && !a.inInputs) continue
    if (!a.keys.some((k) => matches(parse(k), e))) continue
    if (a.enabled && !a.enabled()) continue
    e.preventDefault()
    a.run()
    return
  }
}
