<script lang="ts">
  import { Check, FileText, Loader2, RotateCcw, TriangleAlert, X } from 'lucide-svelte'
  import { quintOut } from 'svelte/easing'
  import { fly } from 'svelte/transition'
  import { file, fmtEta, fmtTime } from './api'
  import { dismissJob, go, job, STAGES, startJob } from './state.svelte'

  const current = $derived(STAGES.findIndex((s) => s.key === job.stage))
  const finished = $derived(job.stage === 'done')
  const steps = $derived(
    STAGES.map((s, i) => ({
      ...s,
      done: finished || i < current || job.progress[s.key] >= 1,
      active: !finished && i === current && job.stage !== 'error',
    })),
  )
  let strip: HTMLDivElement | undefined = $state()

  // remaining time of the current stage, counting down between events
  let now = $state(Date.now())
  $effect(() => {
    const t = setInterval(() => (now = Date.now()), 1000)
    return () => clearInterval(t)
  })
  const left = $derived(job.eta == null ? null : job.eta - (now - job.etaAt) / 1000)

  // keep the newest page in view
  $effect(() => {
    job.pages.length
    strip?.scrollTo({ left: strip.scrollWidth, behavior: 'smooth' })
  })
</script>

<section class="panel relative mx-auto max-w-5xl p-4 sm:p-6" in:fly={{ y: 8, duration: 400, easing: quintOut }}>
  {#if finished || job.stage === 'error'}
    <button class="absolute top-2 right-2 grid size-8 place-items-center pointer-coarse:size-11 sm:top-4 sm:right-4 rounded-lg text-fg-3 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg" onclick={dismissJob} aria-label="Dismiss"><X size={16} /></button>
  {/if}

  <div class="flex items-center gap-3 pr-10 sm:gap-4">
    {#if job.meta}
      <img src={`https://i.ytimg.com/vi/${job.meta.id}/mqdefault.jpg`} alt="" class="h-12 shrink-0 rounded-lg sm:h-14" />
      <div class="min-w-0">
        <div class="truncate text-lg font-medium">{job.meta.title}</div>
        <div class="truncate text-sm text-fg-2">{job.meta.music || job.meta.uploader} · <span class="font-mono tabular-nums">{fmtTime(job.meta.duration)}</span></div>
      </div>
    {:else}
      <div class="grid h-14 w-24 place-items-center rounded-lg bg-raised"><Loader2 size={18} class="animate-spin text-fg-3" /></div>
      <div class="truncate text-sm text-fg-2">{job.url}</div>
    {/if}
  </div>

  <!-- stepper -->
  <ol class="mt-6 grid grid-cols-2 gap-3 sm:grid-cols-4">
    {#each steps as { done, active, ...s }, i}
      <li class="rounded-xl border p-4 transition-colors duration-300 ease-out {active ? 'border-accent/30 bg-raised' : 'border-fg/8 bg-transparent'}">
        <div class="flex items-center gap-2 text-sm font-medium {done || active ? 'text-fg' : 'text-fg-3'}">
          <span class="grid size-5 shrink-0 place-items-center rounded-full font-mono text-xs {done ? 'bg-positive/15 text-positive' : active ? 'text-accent' : 'border border-fg/12'}">
            {#if done}<Check size={12} />{:else if active}<Loader2 size={14} class="animate-spin" />{:else}{i + 1}{/if}
          </span>
          {s.label}
        </div>
        <div class="mt-3 h-1 overflow-hidden rounded-full bg-fg/8">
          <div
            class="h-full w-full origin-left rounded-full transition-transform duration-500 ease-out {done ? 'bg-fg-3' : 'bg-accent'}"
            style:transform={`scaleX(${done ? 1 : active ? job.progress[s.key] : 0})`}
          ></div>
        </div>
        <div class="mt-2 text-xs text-fg-3">
          {#if s.key === 'pages' && job.pages.length}<span class="font-mono tabular-nums">{job.pages.length}</span> found
          {:else if s.key === 'ocr' && job.bars != null}<span class="font-mono tabular-nums">{job.bars}</span> bars
          {:else}{s.hint}{/if}
          {#if active && left != null}
            <div class="mt-1 text-fg-2">{#if left > 0.5}about <span class="font-mono tabular-nums">{fmtEta(left)}</span> left{:else}almost done…{/if}</div>
          {/if}
        </div>
      </li>
    {/each}
  </ol>

  <!-- pages appearing live -->
  {#if job.pages.length && job.song}
    <div bind:this={strip} class="mt-6 flex gap-3 overflow-x-auto pb-2">
      {#each job.pages as p (p.index)}
        <figure class="w-60 shrink-0 sm:w-72 overflow-hidden rounded-lg border border-fg/8 bg-white" in:fly={{ x: 12, duration: 300, easing: quintOut }}>
          <img src={file(job.song, p.image)} alt={`page ${p.index}`} class="w-full" />
          <figcaption class="flex justify-between bg-ink px-3 py-1.5 text-xs text-fg-3">
            <span>{p.label || `Page ${p.index + 1}`}</span><span class="font-mono tabular-nums">{fmtTime(p.start)}</span>
          </figcaption>
        </figure>
      {/each}
    </div>
  {/if}

  {#each job.warnings as w}
    <div class="mt-4 flex items-start gap-2 rounded-xl border border-accent/25 bg-accent/8 p-3 text-sm text-fg"><TriangleAlert size={16} class="mt-0.5 shrink-0 text-accent" />{w}</div>
  {/each}
  {#if job.stage === 'error' || job.error}
    <div class="mt-4 flex items-start gap-2 rounded-xl border border-negative/30 bg-negative/10 p-3 text-sm text-fg">
      <TriangleAlert size={16} class="mt-0.5 shrink-0 text-negative" />
      <div class="min-w-0">
        <pre class="font-sans whitespace-pre-wrap">{job.error}</pre>
        {#if job.hint}<p class="mt-1 text-fg-2">{job.hint}</p>{/if}
        {#if job.details}
          <details class="mt-2 text-xs text-fg-3">
            <summary class="cursor-pointer select-none transition-colors duration-150 ease-out hover:text-fg-2">Details</summary>
            <pre class="mt-2 max-h-40 overflow-auto rounded-lg bg-ink p-3 font-mono whitespace-pre-wrap text-fg-2">{job.details}</pre>
          </details>
        {/if}
      </div>
    </div>
    <button class="btn-ghost mt-3" onclick={() => startJob(job.url, true)}><RotateCcw size={16} class="text-fg-2" /> Try again</button>
  {/if}

  {#if finished && job.song}
    <div class="mt-6 flex flex-wrap items-center justify-between gap-4 rounded-xl border border-fg/8 bg-raised p-4" in:fly={{ y: 8, duration: 300, easing: quintOut }}>
      <div class="inline-flex items-center gap-2 text-sm text-fg"><Check size={16} class="shrink-0 text-positive" /><span>Done: <span class="font-mono tabular-nums">{job.pages.length}</span> pages, <span class="font-mono tabular-nums">{job.bars}</span> bars</span></div>
      <button class="btn-primary" onclick={() => { go(`#/song/${job.song}`); dismissJob() }}><FileText size={16} /> Open the sheet</button>
    </div>
  {/if}
</section>
