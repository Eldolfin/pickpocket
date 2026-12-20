<script lang="ts">
  import { Check, CircleAlert, Loader2, RefreshCw, TriangleAlert, X } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { refreshHealth, system } from './state.svelte'

  onMount(refreshHealth)
</script>

<section class="mx-auto max-w-3xl pt-8">
  <div class="mb-6 flex items-end justify-between gap-4">
    <div>
      <h1 class="text-2xl font-medium tracking-tight">System</h1>
      <p class="mt-1 text-sm text-fg-2">
        The programs video-to-tab relies on.
        {#if system.health}<span class="text-fg-3">Version <span class="font-mono tabular-nums">{system.health.version}</span>, OCR: {system.health.ocr}</span>{/if}
      </p>
    </div>
    <button class="btn-ghost" onclick={refreshHealth} disabled={system.loading}>
      {#if system.loading}<Loader2 size={16} class="animate-spin text-fg-2" />{:else}<RefreshCw size={16} class="text-fg-2" />{/if} Check again
    </button>
  </div>

  {#if system.error}
    <div class="mb-4 flex items-start gap-2 rounded-xl border border-negative/30 bg-negative/10 p-3 text-sm text-fg">
      <TriangleAlert size={16} class="mt-0.5 shrink-0 text-negative" /> Could not check: {system.error}
    </div>
  {/if}

  {#if system.health}
    {#if system.health.status === 'ok'}
      <div class="mb-4 flex items-center gap-2 rounded-xl border border-positive/30 bg-positive/10 p-3 text-sm text-fg">
        <Check size={16} class="shrink-0 text-positive" /> Everything needed to process videos is installed.
      </div>
    {:else}
      <div class="mb-4 flex items-start gap-2 rounded-xl border border-negative/30 bg-negative/10 p-3 text-sm text-fg">
        <TriangleAlert size={16} class="mt-0.5 shrink-0 text-negative" /> Something required is missing. Videos can't be processed until it's installed (see below).
      </div>
    {/if}

    <ul class="panel divide-y divide-fg/8">
      {#each system.health.dependencies as d (d.name)}
        <li class="flex gap-3 px-4 py-3.5">
          <span class="mt-0.5 shrink-0">
            {#if d.ok}
              <Check size={16} class="text-positive" />
            {:else if d.required}
              <X size={16} class="text-negative" />
            {:else}
              <CircleAlert size={16} class="text-accent" />
            {/if}
          </span>
          <div class="min-w-0 flex-1">
            <div class="flex flex-wrap items-baseline gap-x-2">
              <span class="font-medium">{d.name}</span>
              {#if d.version}<span class="font-mono text-xs text-fg-2 tabular-nums">{d.version}</span>{/if}
              {#if !d.required}<span class="text-xs text-fg-3">optional</span>{/if}
            </div>
            <div class="text-sm text-fg-2">{d.purpose}</div>
            {#if d.path}<div class="truncate font-mono text-xs text-fg-3" title={d.path}>{d.path}</div>{/if}
            {#if d.detail}<div class="mt-1 text-sm {d.ok ? 'text-fg-2' : d.required ? 'text-negative' : 'text-accent'}">{d.detail}</div>{/if}
            {#if !d.ok && d.hint}<div class="mt-1 text-sm text-fg">{d.hint}</div>{/if}
          </div>
        </li>
      {/each}
    </ul>
  {:else if system.loading}
    <div class="panel grid place-items-center gap-3 py-16 text-sm text-fg-3"><Loader2 size={20} class="animate-spin" /> Checking</div>
  {/if}
</section>
