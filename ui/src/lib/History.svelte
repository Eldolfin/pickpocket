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
    ocr: { label: 'Read from video', hint: 'Output of the tab reading', cls: 'text-sky-300 bg-sky-400/10' },
    edit: { label: 'Edit', hint: 'Saved from the editor', cls: 'text-amber-300 bg-amber-400/10' },
    restore: { label: 'Restored', hint: 'An older version brought back', cls: 'text-fuchsia-300 bg-fuchsia-400/10' },
    backup: { label: 'Kept', hint: 'The tab as it was before being overwritten', cls: 'text-stone-300 bg-white/10' },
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
  <div class="grid place-items-center py-24 text-stone-500">
    {#if error}<span class="text-rose-300">{error}</span>{:else}<Loader2 class="animate-spin" />{/if}
  </div>
{:else if versions.length === 0}
  <div class="glass flex flex-col items-center gap-2 p-10 text-center text-stone-400">
    <HistoryIcon size={28} class="text-stone-500" />
    No saved versions yet. Edits and re-runs will be kept here from now on.
  </div>
{:else}
  <div class="grid gap-4 lg:grid-cols-[20rem_minmax(0,1fr)]">
    <ul class="glass h-fit max-h-[80vh] overflow-y-auto p-1.5">
      {#each versions as v (v.id)}
        <li>
          <button
            class="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-sm transition {selected === v.id ? 'bg-white/10' : 'hover:bg-white/5'}"
            onclick={() => (selected = v.id)}
            title={KIND[v.kind].hint}
          >
            <span class="min-w-0 flex-1">
              <span class="block text-stone-200">{fmt(v.time)}</span>
              <span class="text-xs text-stone-500">{v.bars} bars</span>
            </span>
            {#if v.current}<span class="inline-flex items-center gap-1 text-xs text-emerald-300"><Check size={12} /> current</span>{/if}
            <span class="rounded-md px-1.5 py-0.5 text-[11px] {KIND[v.kind].cls}">{KIND[v.kind].label}</span>
          </button>
        </li>
      {/each}
    </ul>

    <div class="glass flex max-h-[80vh] min-h-64 flex-col overflow-hidden">
      <div class="flex flex-wrap items-center gap-3 border-b border-white/10 px-4 py-2 text-xs text-stone-400">
        <div class="inline-flex rounded-lg border border-white/10 bg-white/5 p-0.5">
          <button class="rounded-md px-2.5 py-1 transition {against === 'current' ? 'bg-white/10 text-stone-100' : ''}" onclick={() => (against = 'current')}>vs current tab</button>
          <button class="rounded-md px-2.5 py-1 transition {against === 'previous' ? 'bg-white/10 text-stone-100' : ''}" onclick={() => (against = 'previous')}>vs previous version</button>
        </div>
        {#if stats}
          <span><span class="text-emerald-300">+{stats.add}</span> <span class="text-rose-300">−{stats.del}</span></span>
        {/if}
        <button class="btn-primary ml-auto px-3 py-1.5 text-xs" onclick={restore} disabled={!sel || sel.current || restoring}>
          {#if restoring}<Loader2 size={14} class="animate-spin" />{:else}<RotateCcw size={14} />{/if} Restore this version
        </button>
      </div>
      {#if error}
        <div class="flex items-start gap-2 border-b border-rose-500/30 bg-rose-500/10 px-4 py-2 text-xs text-rose-200"><TriangleAlert size={14} class="mt-0.5 shrink-0" /><pre class="whitespace-pre-wrap">{error}</pre></div>
      {/if}
      <div class="flex-1 overflow-auto py-2 font-mono text-[13px] leading-6">
        {#if !diff}
          <div class="grid place-items-center py-16 text-stone-500"><Loader2 class="animate-spin" /></div>
        {:else if stats && stats.add + stats.del === 0}
          <p class="px-4 py-6 text-center font-sans text-sm text-stone-500">
            {against === 'current' ? 'Same as the current tab.' : 'Same as the previous version.'}
          </p>
        {:else}
          {#if against === 'previous' && !previous}
            <p class="px-4 pb-2 font-sans text-xs text-stone-500">Oldest version: shown in full.</p>
          {/if}
          {#each shown as l}
            {#if l === null}
              <div class="my-1 bg-white/[0.03] px-4 text-center text-xs text-stone-600">⋯</div>
            {:else}
              <div class="flex whitespace-pre {l.op === '+' ? 'bg-emerald-500/10 text-emerald-200' : l.op === '-' ? 'bg-rose-500/10 text-rose-200' : 'text-stone-400'}">
                <span class="w-10 shrink-0 pr-2 text-right text-stone-600 select-none">{l.a ?? ''}</span>
                <span class="w-10 shrink-0 pr-2 text-right text-stone-600 select-none">{l.b ?? ''}</span>
                <span class="w-4 shrink-0 select-none">{l.op === ' ' ? '' : l.op}</span>
                <span class="pr-4">{l.text}</span>
              </div>
            {/if}
          {/each}
        {/if}
      </div>
      {#if sel}
        <div class="border-t border-white/10 px-4 py-2 text-xs text-stone-500">
          {against === 'current' ? 'Changes restoring this version would make to the current tab.' : 'Changes made by this version.'}
        </div>
      {/if}
    </div>
  </div>
{/if}
