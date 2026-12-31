<script lang="ts">
  import { Check, CircleAlert, Loader2, RefreshCw, TriangleAlert, X } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { APP_NAME } from './brand'
  import { appVersion, go, refreshHealth, refreshVersion, system } from './state.svelte'
  import VersionBadge from './VersionBadge.svelte'

  onMount(() => {
    refreshHealth()
    refreshVersion()
  })

  const when = (t: number) => new Date(t * 1000).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
  const secs = (s: number) => (s < 60 ? `${s.toFixed(s < 10 ? 1 : 0)}s` : `${Math.floor(s / 60)}m${String(Math.round(s % 60)).padStart(2, '0')}s`)
</script>

<section class="mx-auto max-w-3xl pt-8">
  <div class="mb-6 flex items-end justify-between gap-4">
    <div>
      <h1 class="text-2xl font-medium tracking-tight">System</h1>
      <p class="mt-1 text-sm text-fg-2">
        The programs {APP_NAME} relies on.
        {#if system.health}<span class="text-fg-3">Version <span class="font-mono tabular-nums">{system.health.version}</span>, OCR: {system.health.ocr}</span>{/if}
      </p>
    </div>
    <button class="btn-ghost" onclick={() => (refreshHealth(), refreshVersion())} disabled={system.loading}>
      {#if system.loading}<Loader2 size={16} class="animate-spin text-fg-2" />{:else}<RefreshCw size={16} class="text-fg-2" />{/if} Check again
    </button>
  </div>

  {#if system.error}
    <div class="mb-4 flex items-start gap-2 rounded-xl border border-negative/30 bg-negative/10 p-3 text-sm text-fg">
      <TriangleAlert size={16} class="mt-0.5 shrink-0 text-negative" /> Could not check: {system.error}
    </div>
  {/if}

  {#if appVersion.info?.commit}
    <div class="panel mb-4 px-4 py-3.5">
      <h2 class="mb-1.5 text-xs font-medium tracking-wide text-fg-3 uppercase">Running build</h2>
      <VersionBadge full />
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

    <h2 class="mt-10 mb-1 text-lg font-medium tracking-tight">Recent jobs</h2>
    <p class="mb-4 text-sm text-fg-2">The last videos processed, with how long each stage took.</p>
    {#if system.health.recent_jobs.length}
      <ul class="panel divide-y divide-fg/8">
        {#each system.health.recent_jobs as j, i (i)}
          <li class="flex gap-3 px-4 py-3.5">
            <span class="mt-0.5 shrink-0">
              {#if j.status === 'done'}<Check size={16} class="text-positive" />{:else}<X size={16} class="text-negative" />{/if}
            </span>
            <div class="min-w-0 flex-1">
              <div class="flex flex-wrap items-baseline gap-x-2">
                {#if j.status === 'done' && j.song}
                  <button class="truncate text-left font-medium hover:underline" onclick={() => go(`#/song/${j.song}`)}>{j.title || j.song}</button>
                {:else}
                  <span class="truncate font-medium">{j.title || j.song || j.url}</span>
                {/if}
                <span class="text-xs text-fg-3">{when(j.started)}</span>
              </div>
              <div class="text-sm text-fg-2">
                <span class="tabular-nums">{secs(j.seconds)}</span>
                {#if j.pages != null}· {j.pages} pages{/if}
                {#if j.bars != null}· {j.bars} bars{/if}
                {#if j.warnings.length}· <span class="text-accent">{j.warnings.length} warning{j.warnings.length > 1 ? 's' : ''}</span>{/if}
              </div>
              {#if j.stages.length}
                <div class="font-mono text-xs text-fg-3 tabular-nums">
                  {j.stages.map((s) => `${s.stage} ${secs(s.seconds)}`).join(' · ')}
                </div>
              {/if}
              {#if j.error}<div class="mt-1 text-sm text-negative">{j.error}</div>{/if}
              {#if j.warnings.length}
                <details class="mt-1 text-sm">
                  <summary class="cursor-pointer text-fg-2">Warnings</summary>
                  <ul class="mt-1 list-disc pl-5 text-fg-2">
                    {#each j.warnings as w, k (k)}<li>{w}</li>{/each}
                  </ul>
                </details>
              {/if}
            </div>
          </li>
        {/each}
      </ul>
    {:else}
      <div class="panel py-10 text-center text-sm text-fg-3">No jobs yet.</div>
    {/if}
  {:else if system.loading}
    <div class="panel grid place-items-center gap-3 py-16 text-sm text-fg-3"><Loader2 size={20} class="animate-spin" /> Checking</div>
  {/if}
</section>
