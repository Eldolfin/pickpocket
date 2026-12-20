<script lang="ts">
  import { Check, FileText, Loader2, RotateCcw, TriangleAlert, X } from 'lucide-svelte'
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

<section class="glass relative mx-auto max-w-5xl overflow-hidden p-6" in:fly={{ y: 16 }}>
  {#if finished || job.stage === 'error'}
    <button class="absolute top-4 right-4 text-stone-500 hover:text-stone-200" onclick={dismissJob} aria-label="Dismiss"><X size={18} /></button>
  {/if}

  <div class="flex items-center gap-4">
    {#if job.meta}
      <img src={`https://i.ytimg.com/vi/${job.meta.id}/mqdefault.jpg`} alt="" class="h-14 rounded-lg" />
      <div class="min-w-0">
        <div class="truncate text-lg font-semibold">{job.meta.title}</div>
        <div class="truncate text-sm text-stone-400">{job.meta.music || job.meta.uploader} · {fmtTime(job.meta.duration)}</div>
      </div>
    {:else}
      <div class="grid h-14 w-24 place-items-center rounded-lg bg-white/5"><Loader2 class="animate-spin text-stone-500" /></div>
      <div class="truncate text-sm text-stone-400">{job.url}</div>
    {/if}
  </div>

  <!-- stepper -->
  <ol class="mt-6 grid grid-cols-2 gap-3 sm:grid-cols-4">
    {#each steps as { done, active, ...s }, i}
      <li class="rounded-xl border p-3 transition {active ? 'border-amber-400/40 bg-amber-400/5' : 'border-white/5 bg-white/[0.02]'}">
        <div class="flex items-center gap-2 text-sm font-medium {done || active ? 'text-stone-100' : 'text-stone-500'}">
          <span class="grid size-5 place-items-center rounded-full text-[11px] {done ? 'bg-emerald-400 text-stone-950' : active ? 'bg-amber-400 text-stone-950' : 'bg-white/10'}">
            {#if done}<Check size={12} strokeWidth={3} />{:else if active}<Loader2 size={12} class="animate-spin" />{:else}{i + 1}{/if}
          </span>
          {s.label}
        </div>
        <div class="mt-2 h-1 overflow-hidden rounded-full bg-white/10">
          <div
            class="h-full rounded-full bg-gradient-to-r from-amber-400 to-rose-500 transition-all duration-500 {active && job.progress[s.key] === 0 ? 'w-1/4 animate-pulse' : ''}"
            style:width={done ? '100%' : active && job.progress[s.key] > 0 ? `${job.progress[s.key] * 100}%` : undefined}
          ></div>
        </div>
        <div class="mt-2 text-xs text-stone-500">
          {#if s.key === 'pages' && job.pages.length}{job.pages.length} found
          {:else if s.key === 'ocr' && job.bars != null}{job.bars} bars
          {:else}{s.hint}{/if}
          {#if active && left != null}
            <div class="mt-1 text-stone-400">{left > 0.5 ? `about ${fmtEta(left)} left` : 'almost done…'}</div>
          {/if}
        </div>
      </li>
    {/each}
  </ol>

  <!-- pages appearing live -->
  {#if job.pages.length && job.song}
    <div bind:this={strip} class="mt-5 flex gap-3 overflow-x-auto pb-2">
      {#each job.pages as p (p.index)}
        <figure class="w-72 shrink-0 overflow-hidden rounded-lg border border-white/10 bg-white" in:fly={{ x: 30, duration: 400 }}>
          <img src={file(job.song, p.image)} alt={`page ${p.index}`} class="w-full" />
          <figcaption class="flex justify-between bg-stone-900 px-2 py-1 text-[11px] text-stone-400">
            <span>{p.label || `page ${p.index + 1}`}</span><span>{fmtTime(p.start)}</span>
          </figcaption>
        </figure>
      {/each}
    </div>
  {/if}

  {#each job.warnings as w}
    <div class="mt-4 flex items-start gap-2 rounded-xl border border-amber-400/30 bg-amber-400/10 p-3 text-sm text-amber-200"><TriangleAlert size={16} class="mt-0.5 shrink-0" />{w}</div>
  {/each}
  {#if job.stage === 'error' || job.error}
    <div class="mt-4 flex items-start gap-2 rounded-xl border border-rose-500/30 bg-rose-500/10 p-3 text-sm text-rose-200">
      <TriangleAlert size={16} class="mt-0.5 shrink-0" />
      <div class="min-w-0">
        <pre class="font-sans whitespace-pre-wrap">{job.error}</pre>
        {#if job.hint}<p class="mt-1 text-rose-100/80">{job.hint}</p>{/if}
        {#if job.details}
          <details class="mt-2 text-xs text-rose-200/70">
            <summary class="cursor-pointer select-none">Details</summary>
            <pre class="mt-1 max-h-40 overflow-auto whitespace-pre-wrap">{job.details}</pre>
          </details>
        {/if}
      </div>
    </div>
    <button class="btn-ghost mt-3" onclick={() => startJob(job.url, true)}><RotateCcw size={15} /> Try again</button>
  {/if}

  {#if finished && job.song}
    <div class="mt-6 flex items-center justify-between rounded-xl bg-emerald-400/10 p-4" in:fly={{ y: 8 }}>
      <div class="text-sm text-emerald-200">Done: {job.pages.length} pages, {job.bars} bars.</div>
      <button class="btn-primary" onclick={() => { go(`#/song/${job.song}`); dismissJob() }}><FileText size={16} /> Open the sheet</button>
    </div>
  {/if}
</section>
