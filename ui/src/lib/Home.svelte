<script lang="ts">
  import { ArrowRight, Clock, FileMusic, Layers, ListPlus, Loader2, TriangleAlert } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { fmtTime } from './api'
  import JobProgress from './JobProgress.svelte'
  import Queue from './Queue.svelte'
  import TabSample from './TabSample.svelte'
  import { go, job, library, queue, refreshLibrary, submit } from './state.svelte'

  let url = $state('')
  let wholePlaylist = $state(true)
  // several links, one per line (or separated by spaces)
  const urls = $derived(url.split(/\s+/).filter(Boolean))
  const isVideo = (u: string) => /(youtube\.com\/(watch\?(.*&)?v=|shorts\/|embed\/)|youtu\.be\/)[\w-]{11}/.test(u) || /^[\w-]{11}$/.test(u)
  const isPlaylist = (u: string) => /youtube\.com\/.*[?&]list=[\w-]+/.test(u)
  const valid = $derived(urls.length > 0 && urls.every((u) => isVideo(u) || isPlaylist(u)))
  // a video link that is also in a playlist: ask which one is meant
  const mixed = $derived(urls.some((u) => isVideo(u) && isPlaylist(u)))
  const queues = $derived(urls.length > 1 || urls.some((u) => isPlaylist(u) && (!isVideo(u) || wholePlaylist)))
  const busy = $derived(!!job.stage && job.stage !== 'done' && job.stage !== 'error')
  const others = $derived(queue.jobs.some((j) => j.job !== job.id))

  onMount(() => {
    refreshLibrary()
    const t = setInterval(() => {
      if (!busy) refreshLibrary()
    }, 5000)
    return () => clearInterval(t)
  })

  async function onsubmit(e: Event) {
    e.preventDefault()
    if (valid && !queue.adding && (await submit(urls, { playlist: mixed && wholePlaylist }))) url = ''
  }

  function onkeydown(e: KeyboardEvent) {
    // Enter submits, Shift+Enter adds a line for another link
    if (e.key === 'Enter' && !e.shiftKey) onsubmit(e)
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

    <form {onsubmit} class="mt-8 flex max-w-2xl items-end gap-2 rounded-xl border border-fg/8 bg-surface p-1.5 transition-colors duration-150 ease-out focus-within:border-accent/40">
      <textarea
        bind:value={url}
        {onkeydown}
        rows={Math.min(6, url.split('\n').length)}
        placeholder="https://www.youtube.com/watch?v=…"
        aria-label="YouTube links: a video, a playlist, or several links (one per line)"
        class="min-h-10 min-w-0 flex-1 resize-none bg-transparent px-3 py-2 text-base leading-6 outline-none placeholder:text-fg-3 focus-visible:outline-none"
        autocomplete="off"
        spellcheck="false"
      ></textarea>
      <button class="btn-primary h-10" disabled={!valid || queue.adding}>
        {#if queue.adding}<Loader2 size={16} class="animate-spin" /> Adding
        {:else if queues || busy}Queue <ListPlus size={16} />
        {:else}Make tab <ArrowRight size={16} />{/if}
      </button>
    </form>
    <p class="mt-2 text-sm text-fg-3">A video, a playlist, or several links, one per line (<span class="kbd">Shift</span> <span class="kbd">Enter</span>)</p>
    {#if mixed}
      <label class="mt-3 inline-flex items-center gap-2 text-sm text-fg-2">
        <input type="checkbox" bind:checked={wholePlaylist} class="accent-accent" /> Queue the whole playlist, not just this video
      </label>
    {/if}
    {#if queue.error}
      <div class="mt-3 flex max-w-2xl items-start gap-2 rounded-xl border border-negative/30 bg-negative/10 p-3 text-sm text-fg">
        <TriangleAlert size={16} class="mt-0.5 shrink-0 text-negative" />{queue.error}
      </div>
    {/if}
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
{#if others}
  <Queue />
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
          {:else if s.queued}
            <span class="absolute top-3 right-3 inline-flex h-6 items-center gap-1.5 rounded-md bg-ink/85 px-2 text-xs text-fg"><Clock size={12} class="text-fg-2" /> Queued</span>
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
            <span class="ml-auto truncate">{s.uploader}</span>
          </div>
        </div>
      </button>
    {/each}
  </div>
</section>
