<script lang="ts">
  import { ArrowRight, Clock, FileMusic, Layers, Loader2, TriangleAlert } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { fmtTime } from './api'
  import ChannelAvatar from './ChannelAvatar.svelte'
  import JobProgress from './JobProgress.svelte'
  import TabSample from './TabSample.svelte'
  import { go, job, library, refreshLibrary, resumeJob, startJob } from './state.svelte'

  let url = $state('')
  const valid = $derived(/(youtube\.com\/(watch\?v=|shorts\/)|youtu\.be\/)[\w-]{11}/.test(url) || /^[\w-]{11}$/.test(url.trim()))
  const busy = $derived(!!job.stage && job.stage !== 'done' && job.stage !== 'error')

  onMount(() => {
    refreshLibrary()
    resumeJob()
    const t = setInterval(() => {
      if (!busy) refreshLibrary()
      if (!busy || job.stage === 'done') resumeJob()
    }, 5000)
    return () => clearInterval(t)
  })

  function submit(e: Event) {
    e.preventDefault()
    if (valid && !busy) startJob(url.trim())
  }

  const examples = [
    { title: 'The Winner Takes It All', url: 'https://www.youtube.com/watch?v=K643ZIiG-18' },
    { title: 'Nothing Else Matters', url: 'https://www.youtube.com/watch?v=TFFwfZXMnS0' },
    { title: 'Beautiful in White', url: 'https://www.youtube.com/watch?v=DzH7sJITEMU' },
  ]
</script>

<section class="grid items-center gap-12 pt-12 pb-16 sm:pt-20 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)]">
  <div>
    <h1 class="max-w-2xl text-4xl leading-[1.08] font-medium tracking-tight text-balance sm:text-5xl">
      Turn a YouTube guitar lesson into a printable tab sheet
    </h1>
    <p class="mt-4 max-w-xl text-lg leading-7 text-fg-2">
      Paste a fingerstyle tutorial that shows tab on screen. It watches the video, reads every fret, bar, chord and repeat, and engraves a PDF you can edit.
    </p>

    <form onsubmit={submit} class="mt-8 flex max-w-2xl items-center gap-2 rounded-xl border border-fg/8 bg-surface p-1.5 transition-colors duration-150 ease-out focus-within:border-accent/40">
      <input
        bind:value={url}
        placeholder="https://www.youtube.com/watch?v=…"
        aria-label="YouTube link"
        class="h-10 min-w-0 flex-1 bg-transparent px-3 text-base outline-none placeholder:text-fg-3 focus-visible:outline-none"
        autocomplete="off"
        spellcheck="false"
      />
      <button class="btn-primary h-10" disabled={!valid || busy}>
        {#if busy}<Loader2 size={16} class="animate-spin" /> Working{:else}Make tab <ArrowRight size={16} />{/if}
      </button>
    </form>
    <div class="mt-3 flex flex-wrap items-center gap-x-3 gap-y-1 text-sm text-fg-3">
      Try
      {#each examples as ex}
        <button class="rounded underline decoration-fg/20 underline-offset-4 transition-colors duration-150 ease-out hover:text-fg" onclick={() => (url = ex.url)}>{ex.title}</button>
      {/each}
    </div>
  </div>

  <figure class="hidden lg:block">
    <div class="rounded-2xl bg-paper p-6 text-[#1f1b16] shadow-[0_8px_24px_rgb(0_0_0/0.35)]">
      <div class="mb-3 flex items-baseline justify-between text-xs">
        <span class="font-medium">Intro</span>
        <span class="font-mono text-[#7b7266] tabular-nums">bars 1–2</span>
      </div>
      <TabSample />
    </div>
    <figcaption class="mt-3 text-sm text-fg-3">Read from the strip on screen, engraved with Typst</figcaption>
  </figure>
</section>

{#if job.stage}
  <JobProgress />
{/if}

<section class="mt-16">
  <div class="mb-4 flex items-baseline justify-between">
    <h2 class="text-lg font-medium">Your tabs</h2>
    <span class="font-mono text-xs text-fg-3 tabular-nums">{library.songs.length} songs</span>
  </div>
  {#if library.loaded && library.songs.length === 0}
    <div class="panel grid place-items-center gap-3 py-16 text-sm text-fg-3">
      <FileMusic size={24} />
      Nothing yet, paste a link above
    </div>
  {/if}
  <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
    {#each library.songs as s (s.id)}
      <button
        class="group overflow-hidden rounded-2xl border border-fg/8 bg-surface text-left transition-colors duration-150 ease-out hover:border-fg/16 hover:bg-raised"
        onclick={() => go(`#/song/${s.id}`)}
      >
        <div class="relative aspect-video overflow-hidden bg-ink">
          <img src={s.thumbnail} alt="" class="size-full object-cover opacity-90 transition-opacity duration-150 ease-out group-hover:opacity-100" loading="lazy" />
          {#if s.running}
            <span class="absolute top-3 right-3 inline-flex h-6 items-center gap-1.5 rounded-md bg-ink/85 px-2 text-xs text-fg"><Loader2 size={12} class="animate-spin text-accent" /> Processing</span>
          {:else if s.status === 'error' || (s.warnings?.length ?? 0) > 0}
            <span class="absolute top-3 right-3 inline-flex h-6 items-center gap-1.5 rounded-md bg-ink/85 px-2 text-xs text-fg"><TriangleAlert size={12} class="text-negative" /> Check</span>
          {/if}
        </div>
        <div class="px-4 pt-3 pb-4">
          <div class="truncate text-base font-medium">{s.title}</div>
          <div class="mt-0.5 truncate text-sm text-fg-2">{s.music || s.uploader}</div>
          <div class="mt-3 flex items-center gap-4 text-xs text-fg-3">
            <span class="inline-flex items-center gap-1.5"><Layers size={14} /><span><span class="font-mono tabular-nums">{s.pages}</span> pages</span></span>
            <span class="inline-flex items-center gap-1.5"><Clock size={14} /><span class="font-mono tabular-nums">{fmtTime(s.duration || 0)}</span></span>
            {#if s.channel || s.uploader}
              <span class="ml-auto inline-flex min-w-0 items-center gap-1.5" title={s.channel || s.uploader}>
                <ChannelAvatar src={s.avatar} name={s.channel || s.uploader} size={18} />
                <span class="truncate">{s.channel || s.uploader}</span>
              </span>
            {/if}
          </div>
        </div>
      </button>
    {/each}
  </div>
</section>
