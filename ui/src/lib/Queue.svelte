<script lang="ts">
  import { Ban, Check, Clock, Eye, FileText, ListOrdered, Loader2, RotateCcw, TriangleAlert, X } from 'lucide-svelte'
  import { fly } from 'svelte/transition'
  import type { QueuedJob } from './api'
  import { clearFinished, follow, go, job, queue, removeJob, startJob } from './state.svelte'

  const waiting = $derived(queue.jobs.filter((j) => j.status === 'queued').length)
  const hasFinished = $derived(queue.jobs.some((j) => j.status !== 'queued' && j.status !== 'running'))

  const label = (j: QueuedJob) => j.title || j.song

  async function retry(j: QueuedJob) {
    await removeJob(j.job)
    await startJob(j.url, true)
  }
  const pill: Record<QueuedJob['status'], string> = {
    queued: 'bg-white/10 text-stone-300',
    running: 'bg-amber-400/90 text-stone-950',
    done: 'bg-emerald-400/90 text-stone-950',
    error: 'bg-rose-500/90 text-white',
    cancelled: 'bg-white/5 text-stone-500',
  }
</script>

<section class="glass mx-auto mt-6 max-w-5xl p-5" in:fly={{ y: 16 }}>
  <div class="mb-3 flex items-center justify-between">
    <h2 class="flex items-center gap-2 text-sm font-semibold"><ListOrdered size={16} /> Queue <span class="font-normal text-stone-500">{waiting ? `${waiting} waiting` : ''}</span></h2>
    {#if hasFinished}
      <button class="text-xs text-stone-500 hover:text-stone-200" onclick={clearFinished}>Clear finished</button>
    {/if}
  </div>
  <ol class="flex flex-col gap-1.5">
    {#each queue.jobs as j, i (j.job)}
      <li class="flex items-center gap-3 rounded-xl border px-3 py-2 {j.job === job.id ? 'border-amber-400/40 bg-amber-400/5' : 'border-white/5 bg-white/[0.02]'}">
        <span class="w-5 text-right text-xs text-stone-600">{i + 1}</span>
        <img src={`https://i.ytimg.com/vi/${j.song}/default.jpg`} alt="" class="h-9 w-12 shrink-0 rounded object-cover" loading="lazy" />
        <div class="min-w-0 flex-1">
          <div class="truncate text-sm {j.status === 'cancelled' ? 'text-stone-500 line-through' : ''}">{label(j)}</div>
          {#if j.status === 'error' && j.error}
            <div class="truncate text-xs text-rose-300" title={j.error}>{j.error}</div>
          {:else}
            <div class="truncate text-xs text-stone-500">{j.url}</div>
          {/if}
        </div>
        <span class="inline-flex shrink-0 items-center gap-1 rounded-full px-2 py-0.5 text-xs font-medium {pill[j.status]}">
          {#if j.status === 'running'}<Loader2 size={12} class="animate-spin" />
          {:else if j.status === 'queued'}<Clock size={12} />
          {:else if j.status === 'done'}<Check size={12} />
          {:else if j.status === 'error'}<TriangleAlert size={12} />
          {:else}<Ban size={12} />{/if}
          {j.status}
        </span>
        <div class="flex w-16 shrink-0 justify-end gap-1 text-stone-500">
          {#if j.status === 'running' && j.job !== job.id}
            <button class="hover:text-stone-200" title="Follow" aria-label="Follow" onclick={() => follow(j)}><Eye size={16} /></button>
          {/if}
          {#if j.status === 'done'}
            <button class="hover:text-stone-200" title="Open the sheet" aria-label="Open the sheet" onclick={() => go(`#/song/${j.song}`)}><FileText size={16} /></button>
          {/if}
          {#if j.status === 'error' || j.status === 'cancelled'}
            <button class="hover:text-stone-200" title="Try again" aria-label="Try again" onclick={() => retry(j)}><RotateCcw size={16} /></button>
          {/if}
          {#if j.status !== 'running'}
            <button class="hover:text-stone-200" title={j.status === 'queued' ? 'Cancel' : 'Remove from the list'} aria-label={j.status === 'queued' ? 'Cancel' : 'Remove'} onclick={() => removeJob(j.job)}><X size={16} /></button>
          {/if}
        </div>
      </li>
    {/each}
  </ol>
</section>
