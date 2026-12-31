<script lang="ts">
  import { Check, History as HistoryIcon, Loader2, RotateCcw, TriangleAlert } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { api, type SongDetail, type Version, type VersionKind } from './api'
  import { diffLines, hunks } from './diff'

  let { song, onRestored }: { song: SongDetail; onRestored: () => void } = $props()

  let versions = $state<Version[] | null>(null)
  let selected = $state<string | null>(null)
  let against = $state<'current' | 'previous'>('current')
  let texts = $state<Record<string, string>>({})
  let restoring = $state(false)
  let error = $state<string | null>(null)

  const KIND: Record<VersionKind, { label: string; hint: string; cls: string }> = {
    ocr: { label: 'Read from video', hint: 'Output of the tab reading', cls: 'text-accent bg-accent/10' },
    edit: { label: 'Edit', hint: 'Saved from the editor', cls: 'text-fg-2 bg-raised' },
    restore: { label: 'Restored', hint: 'An older version brought back', cls: 'text-fg-2 bg-raised' },
    backup: { label: 'Kept', hint: 'The tab as it was before being overwritten', cls: 'text-fg-3 bg-raised' },
  }

  async function refresh() {
    try {
      versions = await api.history(song.id)
      if (!versions.some((v) => v.id === selected)) selected = (versions.find((v) => !v.current) ?? versions[0])?.id ?? null
    } catch (e) {
      error = (e as Error).message
    }
  }
  onMount(refresh)

  const index = $derived(versions?.findIndex((v) => v.id === selected) ?? -1)
  const sel = $derived(versions && index >= 0 ? versions[index] : null)
  const previous = $derived(versions && index >= 0 ? (versions[index + 1] ?? null) : null)

  // fetch the texts needed for the diff
  $effect(() => {
    for (const v of [sel, against === 'previous' ? previous : null])
      if (v && !(v.id in texts))
        api
          .version(song.id, v.id)
          .then((r) => (texts[v.id] = r.text))
          .catch((e) => (error = (e as Error).message))
  })

  const before = $derived(against === 'current' ? song.tab : previous ? (texts[previous.id] ?? null) : '')
  const after = $derived(sel ? (texts[sel.id] ?? null) : null)
  const diff = $derived(before !== null && after !== null ? diffLines(before, after) : null)
  const shown = $derived(diff ? hunks(diff) : [])
  const stats = $derived(
    diff ? { add: diff.filter((l) => l.op === '+').length, del: diff.filter((l) => l.op === '-').length } : null,
  )

  async function restore() {
    if (!sel) return
    restoring = true
    error = null
    try {
      const res = await api.restore(song.id, sel.id)
      if (res.error) error = res.error
      onRestored()
      await refresh()
    } catch (e) {
      error = (e as Error).message
    } finally {
      restoring = false
    }
  }

  const fmt = (t: number) =>
    new Date(t).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
</script>

{#if versions === null}
  <div class="grid place-items-center py-24 text-fg-3">
    {#if error}<span class="text-sm text-negative">{error}</span>{:else}<Loader2 size={20} class="animate-spin" />{/if}
  </div>
{:else if versions.length === 0}
  <div class="panel flex flex-col items-center gap-3 p-10 text-center text-sm text-fg-2">
    <HistoryIcon size={24} class="text-fg-3" />
    No saved versions yet. Edits and re-runs will be kept here from now on
  </div>
{:else}
  <div class="grid gap-4 lg:grid-cols-[20rem_minmax(0,1fr)]">
    <ul class="panel h-fit max-h-[80vh] overflow-y-auto p-1.5">
      {#each versions as v (v.id)}
        <li>
          <button
            class="flex w-full items-center gap-2 rounded-lg px-3 py-2 text-left text-sm transition-colors duration-150 ease-out {selected === v.id ? 'bg-raised text-fg' : 'text-fg-2 hover:bg-raised/60'}"
            onclick={() => (selected = v.id)}
            aria-pressed={selected === v.id}
            title={KIND[v.kind].hint}
          >
            <span class="min-w-0 flex-1">
              <span class="block tabular-nums">{fmt(v.time)}</span>
              <span class="text-xs text-fg-3"><span class="font-mono tabular-nums">{v.bars}</span> bars</span>
            </span>
            {#if v.current}<span class="inline-flex items-center gap-1 text-xs text-fg-2"><Check size={12} class="text-positive" /> Current</span>{/if}
            <span class="rounded-md px-1.5 py-0.5 text-[11px] {KIND[v.kind].cls}">{KIND[v.kind].label}</span>
          </button>
        </li>
      {/each}
    </ul>

    <div class="panel flex max-h-[80vh] min-h-64 flex-col overflow-hidden">
      <div class="flex min-h-12 flex-wrap items-center gap-3 border-b border-fg/8 px-4 py-2 text-xs text-fg-3">
        <div class="inline-flex rounded-lg border border-fg/8 bg-page p-0.5">
          <button class="h-7 rounded-md px-2.5 transition-colors duration-150 ease-out {against === 'current' ? 'bg-raised text-fg' : 'hover:text-fg-2'}" aria-pressed={against === 'current'} onclick={() => (against = 'current')}>vs current tab</button>
          <button class="h-7 rounded-md px-2.5 transition-colors duration-150 ease-out {against === 'previous' ? 'bg-raised text-fg' : 'hover:text-fg-2'}" aria-pressed={against === 'previous'} onclick={() => (against = 'previous')}>vs previous version</button>
        </div>
        {#if stats}
          <span class="font-mono tabular-nums"><span class="text-positive">+{stats.add}</span> <span class="text-negative">−{stats.del}</span></span>
        {/if}
        <button class="btn-primary ml-auto h-8 px-3 text-xs" onclick={restore} disabled={!sel || sel.current || restoring}>
          {#if restoring}<Loader2 size={14} class="animate-spin" />{:else}<RotateCcw size={14} />{/if} Restore this version
        </button>
      </div>
      {#if error}
        <div class="flex items-start gap-2 border-b border-negative/30 bg-negative/10 px-4 py-2 text-xs text-fg"><TriangleAlert size={14} class="mt-0.5 shrink-0 text-negative" /><pre class="whitespace-pre-wrap">{error}</pre></div>
      {/if}
      <div class="flex-1 overflow-auto bg-ink py-2 font-mono text-[13px] leading-6">
        {#if !diff}
          <div class="grid place-items-center py-16 text-fg-3"><Loader2 size={20} class="animate-spin" /></div>
        {:else if stats && stats.add + stats.del === 0}
          <p class="px-4 py-6 text-center font-sans text-sm text-fg-3">
            {against === 'current' ? 'Same as the current tab' : 'Same as the previous version'}
          </p>
        {:else}
          {#if against === 'previous' && !previous}
            <p class="px-4 pb-2 font-sans text-xs text-fg-3">Oldest version, shown in full</p>
          {/if}
          {#each shown as l}
            {#if l === null}
              <div class="my-1 bg-surface px-4 text-center text-xs text-fg-3">⋯</div>
            {:else}
              <div class="flex whitespace-pre {l.op === '+' ? 'bg-positive/10 text-fg' : l.op === '-' ? 'bg-negative/10 text-fg' : 'text-fg-2'}">
                <span class="w-10 shrink-0 pr-2 text-right text-fg-3 tabular-nums select-none">{l.a ?? ''}</span>
                <span class="w-10 shrink-0 pr-2 text-right text-fg-3 tabular-nums select-none">{l.b ?? ''}</span>
                <span class="w-4 shrink-0 select-none {l.op === '+' ? 'text-positive' : 'text-negative'}">{l.op === ' ' ? '' : l.op}</span>
                <span class="pr-4">{l.text}</span>
              </div>
            {/if}
          {/each}
        {/if}
      </div>
      {#if sel}
        <div class="border-t border-fg/8 px-4 py-2 text-xs text-fg-3">
          {against === 'current' ? 'Changes restoring this version would make to the current tab' : 'Changes made by this version'}
        </div>
      {/if}
    </div>
  </div>
{/if}
