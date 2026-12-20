<script lang="ts">
  import { ChevronRight, CornerDownLeft, Search } from 'lucide-svelte'
  import { tick } from 'svelte'
  import { actions, keyLabel, palette, type Action } from './actions.svelte'
  import { fuzzyMatch, highlight } from './fuzzy'

  // The command palette (⌘K): fuzzy search over the registered actions and what they pick
  // from (songs, sections…). Picking an action with choices lists them.

  type Item = {
    key: string
    label: string
    hint?: string
    keys?: string[]
    /** Lists its choices instead of running. */
    opens?: boolean
    positions: number[]
    score: number
    run: () => void
  }

  const MAX = 60

  let dialog: HTMLDialogElement | undefined = $state()
  let input: HTMLInputElement | undefined = $state()
  let list: HTMLElement | undefined = $state()
  let query = $state('')
  let active = $state(0)

  $effect(() => {
    if (!dialog) return
    if (palette.open && !dialog.open) {
      query = ''
      dialog.showModal()
      input?.focus()
    } else if (!palette.open && dialog.open) dialog.close()
  })

  const usable = (a: Action) => a.id !== 'app.palette' && (!a.enabled || a.enabled())
  const picking = $derived(palette.action ? actions.all.find((a) => a.id === palette.action && a.choices && usable(a)) : undefined)

  /** Match on the label (highlighted), else on everything it's found by. */
  function match(label: string, extra: string) {
    if (!query.trim()) return { score: 0, positions: [] }
    const m = fuzzyMatch(query, label)
    if (m) return m
    const more = fuzzyMatch(query, `${label} ${extra}`)
    return more && { score: more.score - 50, positions: more.positions.filter((i) => i < label.length) }
  }

  function choiceItems(a: Action): Item[] {
    const out: Item[] = []
    for (const c of a.choices?.(query) ?? []) {
      const m = match(c.label, `${c.hint ?? ''} ${c.keywords ?? ''}`)
      if (m) out.push({ key: `${a.id}/${c.id}`, label: c.label, hint: c.hint ?? a.group, ...m, run: c.run })
    }
    return out
  }

  const items = $derived.by((): Item[] => {
    if (picking) {
      const out = choiceItems(picking)
      return (query.trim() ? out.sort((a, b) => b.score - a.score) : out).slice(0, MAX)
    }
    const all = actions.all.filter(usable)
    // the page's actions (registered last) first
    const groups = [...new Set(all.map((a) => a.group).reverse())]
    const out: Item[] = []
    for (const a of [...all].sort((x, y) => groups.indexOf(x.group) - groups.indexOf(y.group))) {
      const m = match(a.label, `${a.group} ${a.keywords ?? ''}`)
      if (m) out.push({ key: a.id, label: a.label, hint: a.group, keys: a.keys, opens: a.choices != null, ...m, run: a.run })
    }
    if (!query.trim()) return out
    for (const a of all) if (a.choices) out.push(...choiceItems(a))
    return out.sort((a, b) => b.score - a.score).slice(0, MAX)
  })

  $effect(() => {
    void query
    void palette.action
    active = 0
  })
  $effect(() => {
    if (active >= items.length) active = Math.max(0, items.length - 1)
  })
  $effect(() => {
    list?.querySelector(`[data-index="${active}"]`)?.scrollIntoView({ block: 'nearest' })
  })

  async function pick(item: Item | undefined) {
    if (!item) return
    if (item.opens) {
      palette.action = item.key
      query = ''
      await tick()
      input?.focus()
      return
    }
    dialog?.close()
    item.run()
  }

  function back() {
    palette.action = null
    query = ''
  }

  function onkeydown(e: KeyboardEvent) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault()
      if (items.length) active = (active + (e.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length
    } else if (e.key === 'Enter') {
      e.preventDefault()
      pick(items[active])
    } else if (picking && (e.key === 'Escape' || (e.key === 'Backspace' && !query))) {
      // back to all actions first
      e.preventDefault()
      back()
    }
  }
</script>

<dialog
  bind:this={dialog}
  onclose={() => {
    palette.open = false
    palette.action = null
  }}
  onclick={(e) => e.target === dialog && dialog.close()}
  aria-label="Command palette"
  class="panel mx-auto mt-[12vh] w-[min(36rem,calc(100vw-2rem))] p-0 text-fg shadow-2xl backdrop:bg-black/50"
>
  <div class="flex h-12 items-center gap-2 border-b border-fg/8 px-4">
    <Search size={16} class="shrink-0 text-fg-3" />
    {#if picking}
      <button class="inline-flex h-6 shrink-0 items-center rounded-md border border-fg/8 bg-raised px-2 text-xs text-fg-2 transition-colors duration-150 ease-out hover:bg-raised-hover hover:text-fg" onclick={back} title="Back to all actions">{picking.label}</button>
    {/if}
    <input
      bind:this={input}
      bind:value={query}
      {onkeydown}
      role="combobox"
      aria-expanded="true"
      aria-controls="palette-list"
      aria-activedescendant={items[active] ? `palette-${active}` : undefined}
      aria-label="Search actions, songs and sections"
      placeholder={picking?.placeholder ?? 'Search actions, songs, sections…'}
      class="h-full min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-fg-3 focus-visible:outline-none"
      autocomplete="off"
      spellcheck="false"
    />
  </div>
  <div bind:this={list} id="palette-list" role="listbox" aria-label="Results" class="max-h-[min(60vh,26rem)] overflow-y-auto p-1.5">
    {#each items as item, i (item.key)}
      <!-- svelte-ignore a11y_click_events_have_key_events (the input handles the keys) -->
      <div
        id={`palette-${i}`}
        data-index={i}
        role="option"
        tabindex="-1"
        aria-selected={i === active}
        class="flex h-10 cursor-pointer items-center gap-3 rounded-lg px-3 text-sm {i === active ? 'bg-raised text-fg' : 'text-fg-2'}"
        onpointermove={() => (active = i)}
        onclick={() => pick(item)}
      >
        <span class="min-w-0 flex-1 truncate">
          {#each highlight(item.label, item.positions) as run}{#if run.hit}<span class="text-accent">{run.text}</span>{:else}{run.text}{/if}{/each}
        </span>
        {#if item.hint}<span class="max-w-[40%] shrink-0 truncate text-xs text-fg-3">{item.hint}</span>{/if}
        {#if item.keys?.length}<kbd class="kbd shrink-0">{keyLabel(item.keys[0])}</kbd>{/if}
        {#if item.opens}<ChevronRight size={14} class="shrink-0 text-fg-3" />{/if}
      </div>
    {:else}
      <p class="px-3 py-6 text-center text-sm text-fg-3">{picking && !query.trim() ? (picking.placeholder ?? 'Nothing to pick from') : 'No match'}</p>
    {/each}
  </div>
  <div class="flex h-9 items-center gap-4 border-t border-fg/8 px-4 text-xs text-fg-3 pointer-coarse:hidden">
    <span class="inline-flex items-center gap-1.5"><kbd class="kbd">↑</kbd><kbd class="kbd">↓</kbd> Move</span>
    <span class="inline-flex items-center gap-1.5"><kbd class="kbd"><CornerDownLeft size={11} /></kbd> Run</span>
    <span class="inline-flex items-center gap-1.5"><kbd class="kbd">Esc</kbd> {picking ? 'Back' : 'Close'}</span>
  </div>
</dialog>
