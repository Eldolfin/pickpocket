<script lang="ts">
  import { Ban, Check, Clock, Eye, FileText, Loader2, RefreshCw, RotateCcw, TriangleAlert, X } from 'lucide-svelte'
  import { quintOut } from 'svelte/easing'
  import { fly } from 'svelte/transition'
  import type { QueuedJob } from './api'
  import { clearFinished, follow, go, job, queue, removeJob, setUpdates, startJob } from './state.svelte'

  const waiting = $derived(queue.jobs.filter((j) => j.status === 'queued').length)
  const hasFinished = $derived(queue.jobs.some((j) => j.status !== 'queued' && j.status !== 'running'))

  const label = (j: QueuedJob) => j.title || j.song
  const statusLabel: Record<QueuedJob['status'], string> = {
    queued: 'Queued',
    running: 'Processing',
    done: 'Done',
    error: 'Failed',
    cancelled: 'Cancelled',
  }

  const updates = $derived(queue.updates)
  let toggling = $state(false)
  async function toggleUpdates() {
    if (!updates || toggling) return
    toggling = true
    try {
      await setUpdates(!updates.enabled)
    } catch {
    } finally {
      toggling = false
    }
  }

  async function retry(j: QueuedJob) {
    await removeJob(j.job)
    await startJob(j.url, true)
  }

  const iconBtn =
    'grid size-8 place-items-center rounded-lg text-fg-3 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg'
</script>

<section class="panel mx-auto mt-6 max-w-5xl p-6" in:fly={{ y: 8, duration: 400, easing: quintOut }}>
  <div class="mb-4 flex items-baseline justify-between">
    <h2 class="text-base font-medium">
      Queue
      {#if waiting}<span class="ml-2 font-mono text-xs font-normal text-fg-3 tabular-nums">{waiting} waiting</span>{/if}
    </h2>
    {#if hasFinished}
      <button class="rounded text-sm text-fg-3 transition-colors duration-150 ease-out hover:text-fg" onclick={clearFinished}>Clear finished</button>
    {/if}
  </div>
  <ol class="flex flex-col gap-2">
    {#each queue.jobs as j, i (j.job)}
      <li class="flex items-center gap-3 rounded-xl border px-3 py-2 transition-colors duration-300 ease-out {j.job === job.id ? 'border-accent/30 bg-raised' : 'border-fg/8'}">
        <span class="w-5 text-right font-mono text-xs text-fg-3 tabular-nums">{i + 1}</span>
        <img src={`https://i.ytimg.com/vi/${j.song}/default.jpg`} alt="" class="h-9 w-12 shrink-0 rounded-md object-cover" loading="lazy" />
        <div class="min-w-0 flex-1">
          <div class="truncate text-sm {j.status === 'cancelled' ? 'text-fg-3 line-through' : 'text-fg'}">{label(j)}</div>
          {#if j.status === 'error' && j.error}
            <div class="truncate text-xs text-negative" title={j.error}>{j.error}</div>
          {:else if j.update}
            <div class="truncate text-xs text-fg-3">{j.status === 'running' ? 'Updating to the new version' : 'Update to the new version'} · your edits are kept</div>
          {:else}
            <div class="truncate text-xs text-fg-3">{j.url}</div>
          {/if}
        </div>
        <span class="inline-flex h-6 shrink-0 items-center gap-1.5 rounded-md bg-ink/85 px-2 text-xs text-fg">
          {#if j.status === 'running' && j.update}<RefreshCw size={12} class="animate-spin text-accent" />
          {:else if j.status === 'running'}<Loader2 size={12} class="animate-spin text-accent" />
          {:else if j.status === 'queued'}<Clock size={12} class="text-fg-2" />
          {:else if j.status === 'done'}<Check size={12} class="text-positive" />
          {:else if j.status === 'error'}<TriangleAlert size={12} class="text-negative" />
          {:else}<Ban size={12} class="text-fg-3" />{/if}
          {j.update && j.status === 'running' ? 'Updating' : statusLabel[j.status]}
        </span>
        <div class="flex w-[4.5rem] shrink-0 justify-end gap-1">
          {#if j.status === 'running' && j.job !== job.id}
            <button class={iconBtn} title="Follow" aria-label="Follow" onclick={() => follow(j)}><Eye size={16} /></button>
          {/if}
          {#if j.status === 'done'}
            <button class={iconBtn} title="Open the sheet" aria-label="Open the sheet" onclick={() => go(`#/song/${j.song}`)}><FileText size={16} /></button>
          {/if}
          {#if j.status === 'error' || j.status === 'cancelled'}
            <button class={iconBtn} title="Try again" aria-label="Try again" onclick={() => retry(j)}><RotateCcw size={16} /></button>
          {/if}
          {#if j.status !== 'running'}
            <button class={iconBtn} title={j.status === 'queued' ? 'Cancel' : 'Remove from the list'} aria-label={j.status === 'queued' ? 'Cancel' : 'Remove'} onclick={() => removeJob(j.job)}><X size={16} /></button>
          {/if}
        </div>
      </li>
    {/each}
  </ol>
  {#if updates && (updates.pending || updates.enabled === false)}
    <div class="mt-3 flex flex-wrap items-center gap-x-3 gap-y-2 border-t border-fg/8 pt-3 text-xs text-fg-3">
      <RefreshCw size={14} class="shrink-0 text-fg-3" />
      <span class="min-w-0 flex-1">
        {#if updates.pending}
          <span class="font-mono tabular-nums text-fg-2">{updates.pending}</span> {updates.pending === 1 ? 'song was' : 'songs were'} made by an older version
          {updates.enabled ? '· updated one at a time, after your jobs; hand edits are kept' : '· automatic updates are off'}
        {:else}
          Automatic updates of songs made by an older version are off
        {/if}
      </span>
      {#if updates.locked}
        <span title="VTT_AUTO_UPDATE is off on the server">Turned off on the server</span>
      {:else}
        <label class="inline-flex cursor-pointer items-center gap-2 text-fg-2">
          <input type="checkbox" checked={updates.enabled} disabled={toggling} onchange={toggleUpdates} class="accent-accent" />
          Update automatically
        </label>
      {/if}
    </div>
  {/if}
</section>
