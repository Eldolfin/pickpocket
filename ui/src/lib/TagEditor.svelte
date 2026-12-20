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
    <span class="inline-flex items-center gap-1 rounded-full border border-white/10 bg-white/5 py-0.5 pr-1 pl-2.5 text-stone-300">
      #{t}
      <button type="button" class="rounded-full p-0.5 text-stone-500 hover:bg-white/10 hover:text-stone-200" title="Remove tag" onclick={() => remove(t)}>
        <X size={11} />
      </button>
    </span>
  {/each}
  <label class="inline-flex items-center gap-1 rounded-full border border-dashed border-white/15 px-2 py-0.5 text-stone-500 focus-within:border-amber-400/50">
    <Plus size={11} />
    <input
      bind:value={draft}
      onkeydown={keydown}
      onblur={() => add()}
      list={listId}
      placeholder="add tag"
      class="w-24 bg-transparent outline-none placeholder:text-stone-600"
      autocomplete="off"
      spellcheck="false"
    />
  </label>
  <datalist id={listId}>
    {#each offered as t}<option value={t}></option>{/each}
  </datalist>
</form>
