<script lang="ts">
  import { ArrowRight, Clock, FileMusic, Layers, ListPlus, Loader2, Sparkles, TriangleAlert } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { fmtTime } from './api'
  import JobProgress from './JobProgress.svelte'
  import Queue from './Queue.svelte'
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

<section class="pt-10 pb-12 text-center sm:pt-16">
  <div class="mx-auto mb-5 inline-flex items-center gap-2 rounded-full border border-white/10 bg-white/5 px-3 py-1 text-xs text-stone-400">
    <Sparkles size={13} class="text-amber-300" /> Guitar tutorial in, printable tab out
  </div>
  <h1 class="mx-auto max-w-3xl text-4xl font-semibold tracking-tight text-balance sm:text-6xl">
    Turn a YouTube lesson into a <span class="gradient-text">clean tab sheet</span>
  </h1>
  <p class="mx-auto mt-4 max-w-xl text-stone-400 text-balance">
    Paste a fingerstyle tutorial that shows tab on screen. It watches the video, reads every fret, bar, chord and repeat, and engraves a PDF you can edit.
  </p>

  <form {onsubmit} class="glass mx-auto mt-9 flex max-w-2xl items-end gap-2 p-2 shadow-2xl shadow-black/40 focus-within:border-amber-400/40">
    <textarea
      bind:value={url}
      {onkeydown}
      rows={Math.min(6, url.split('\n').length)}
      placeholder="https://www.youtube.com/watch?v=…  (or a playlist, or several links)"
      class="min-w-0 flex-1 resize-none bg-transparent px-3 py-2.5 text-base outline-none placeholder:text-stone-600"
      autocomplete="off"
      spellcheck="false"
    ></textarea>
    <button class="btn-primary py-2.5" disabled={!valid || queue.adding}>
      {#if queue.adding}<Loader2 size={16} class="animate-spin" /> Adding…
      {:else if queues || busy}Queue <ListPlus size={16} />
      {:else}Make tab <ArrowRight size={16} />{/if}
    </button>
  </form>
  {#if mixed}
    <label class="mt-3 inline-flex items-center gap-2 text-sm text-stone-400">
      <input type="checkbox" bind:checked={wholePlaylist} class="accent-amber-400" /> Queue the whole playlist, not just this video
    </label>
  {/if}
  {#if queue.error}
    <div class="mx-auto mt-3 flex max-w-2xl items-start gap-2 rounded-xl border border-rose-500/30 bg-rose-500/10 p-3 text-left text-sm text-rose-200">
      <TriangleAlert size={16} class="mt-0.5 shrink-0" />{queue.error}
    </div>
  {/if}
  <div class="mt-3 flex flex-wrap justify-center gap-2 text-xs text-stone-500">
    Try:
    {#each examples as ex}
      <button class="underline decoration-stone-700 underline-offset-4 hover:text-stone-300" onclick={() => (url = ex.url)}>{ex.title}</button>
    {/each}
  </div>
</section>

{#if job.stage}
  <JobProgress />
{/if}
{#if others}
  <Queue />
{/if}

<section class="mt-14">
  <div class="mb-4 flex items-end justify-between">
    <h2 class="text-lg font-semibold">Your tabs</h2>
    <span class="text-sm text-stone-500">{library.songs.length} songs</span>
  </div>
  {#if library.loaded && library.songs.length === 0}
    <div class="glass grid place-items-center gap-2 py-14 text-stone-500">
      <FileMusic size={28} />
      Nothing yet: paste a link above.
    </div>
  {/if}
  <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
    {#each library.songs as s (s.id)}
      <button
        class="glass group overflow-hidden text-left transition hover:-translate-y-0.5 hover:border-white/20 hover:shadow-xl hover:shadow-black/40"
        onclick={() => go(`#/song/${s.id}`)}
      >
        <div class="relative aspect-video overflow-hidden">
          <img src={s.thumbnail} alt="" class="size-full object-cover opacity-80 transition duration-500 group-hover:scale-105 group-hover:opacity-100" loading="lazy" />
          <div class="absolute inset-0 bg-gradient-to-t from-stone-950 via-stone-950/20 to-transparent"></div>
          <div class="absolute bottom-3 left-4 right-4">
            <div class="truncate text-lg font-semibold">{s.title}</div>
            <div class="truncate text-sm text-stone-400">{s.music || s.uploader}</div>
          </div>
          {#if s.running}
            <span class="absolute top-3 right-3 inline-flex items-center gap-1 rounded-full bg-amber-400/90 px-2 py-0.5 text-xs font-medium text-stone-950"><Loader2 size={12} class="animate-spin" /> processing</span>
          {:else if s.status === 'error' || (s.warnings?.length ?? 0) > 0}
            <span class="absolute top-3 right-3 inline-flex items-center gap-1 rounded-full bg-rose-500/90 px-2 py-0.5 text-xs font-medium text-white"><TriangleAlert size={12} /> check</span>
          {/if}
        </div>
        <div class="flex items-center gap-4 px-4 py-3 text-xs text-stone-500">
          <span class="inline-flex items-center gap-1"><Layers size={13} /> {s.pages} pages</span>
          <span class="inline-flex items-center gap-1"><Clock size={13} /> {fmtTime(s.duration || 0)}</span>
          <span class="ml-auto truncate">{s.uploader}</span>
        </div>
      </button>
    {/each}
  </div>
</section>
