<script lang="ts">
  import { CircleAlert, CircleCheck, CircleX, Loader2, RefreshCw } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { refreshHealth, system } from './state.svelte'

  onMount(refreshHealth)
</script>

<section class="mx-auto max-w-3xl pt-6">
  <div class="mb-6 flex items-end justify-between gap-4">
    <div>
      <h1 class="text-2xl font-semibold tracking-tight">System</h1>
      <p class="mt-1 text-sm text-stone-400">
        The programs video-to-tab relies on.
        {#if system.health}<span class="text-stone-500">video-to-tab {system.health.version}, OCR: {system.health.ocr}</span>{/if}
      </p>
    </div>
    <button class="btn-ghost" onclick={refreshHealth} disabled={system.loading}>
      {#if system.loading}<Loader2 size={16} class="animate-spin" />{:else}<RefreshCw size={16} />{/if} Check again
    </button>
  </div>

  {#if system.error}
    <div class="glass mb-4 border-rose-500/30 px-4 py-3 text-sm text-rose-300">Could not check: {system.error}</div>
  {/if}

  {#if system.health}
    {#if system.health.status === 'ok'}
      <div class="glass mb-4 flex items-center gap-2 border-emerald-500/30 px-4 py-3 text-sm text-emerald-300">
        <CircleCheck size={16} /> Everything needed to process videos is installed.
      </div>
    {:else}
      <div class="glass mb-4 flex items-center gap-2 border-rose-500/30 px-4 py-3 text-sm text-rose-300">
        <CircleX size={16} /> Something required is missing: videos can't be processed until it's fixed (see below).
      </div>
    {/if}

    <ul class="glass divide-y divide-white/5">
      {#each system.health.dependencies as d (d.name)}
        <li class="flex gap-3 px-4 py-3.5">
          <span class="mt-0.5 shrink-0">
            {#if d.ok}
              <CircleCheck size={18} class="text-emerald-400" />
            {:else if d.required}
              <CircleX size={18} class="text-rose-400" />
            {:else}
              <CircleAlert size={18} class="text-amber-400" />
            {/if}
          </span>
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-baseline gap-x-2">
              <span class="font-medium">{d.name}</span>
              {#if d.version}<span class="font-mono text-xs text-stone-400">{d.version}</span>{/if}
              {#if !d.required}<span class="text-xs text-stone-500">optional</span>{/if}
            </div>
            <div class="text-sm text-stone-500">{d.purpose}</div>
            {#if d.path}<div class="truncate font-mono text-xs text-stone-600" title={d.path}>{d.path}</div>{/if}
            {#if d.detail}<div class="mt-1 text-sm {d.ok ? 'text-stone-400' : d.required ? 'text-rose-300' : 'text-amber-300'}">{d.detail}</div>{/if}
            {#if !d.ok && d.hint}<div class="mt-1 text-sm text-stone-300">{d.hint}</div>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {:else if system.loading}
    <div class="glass grid place-items-center gap-2 py-14 text-stone-500"><Loader2 size={24} class="animate-spin" /> Checking…</div>
  {/if}
</section>
