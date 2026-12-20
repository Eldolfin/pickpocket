<script lang="ts">
  import { Plus, X } from 'lucide-svelte'

  let {
    tags,
    suggestions = [],
    onchange,
  }: { tags: string[]; suggestions?: string[]; onchange: (tags: string[]) => void } = $props()

  let draft = $state('')
  const listId = `tags-${Math.random().toString(36).slice(2)}`
  const has = (t: string) => tags.some((x) => x.toLowerCase() === t.toLowerCase())
  const offered = $derived(suggestions.filter((t) => !has(t)))

  function add(e?: Event) {
    e?.preventDefault()
    const t = draft.trim().replace(/\s+/g, ' ')
    draft = ''
    if (t && !has(t)) onchange([...tags, t])
  }

  const remove = (t: string) => onchange(tags.filter((x) => x !== t))

  function keydown(e: KeyboardEvent) {
    if (e.key === ',') add(e)
    else if (e.key === 'Backspace' && !draft && tags.length) remove(tags[tags.length - 1])
  }
</script>

<form class="flex flex-wrap items-center gap-1.5 text-xs" onsubmit={add}>
  {#each tags as t (t)}
    <span class="inline-flex h-6 items-center gap-1 rounded-md border border-fg/8 bg-raised pr-1 pl-2 text-fg-2">
      {t}
      <button type="button" class="grid size-4 place-items-center rounded text-fg-3 transition-colors duration-150 ease-out hover:bg-raised-hover hover:text-fg" title="Remove tag" aria-label={`Remove tag ${t}`} onclick={() => remove(t)}>
        <X size={11} />
      </button>
    </span>
  {/each}
  <label class="inline-flex h-6 items-center gap-1 rounded-md border border-dashed border-fg/16 px-2 text-fg-3 transition-colors duration-150 ease-out focus-within:border-accent/50">
    <Plus size={11} />
    <input
      bind:value={draft}
      onkeydown={keydown}
      onblur={() => add()}
      list={listId}
      placeholder="Add tag"
      aria-label="Add tag"
      class="w-24 bg-transparent outline-none placeholder:text-fg-3 focus-visible:outline-none"
      autocomplete="off"
      spellcheck="false"
    />
  </label>
  <datalist id={listId}>
    {#each offered as t}<option value={t}></option>{/each}
  </datalist>
</form>
