<script lang="ts">
  import { ArrowRight, Clock, FileMusic, Layers, Loader2, Search, Sparkles, Star, TriangleAlert, X } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { fmtTime, type Song } from './api'
  import JobProgress from './JobProgress.svelte'
  import { allTags, go, job, library, refreshLibrary, resumeJob, setLibrary, startJob } from './state.svelte'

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

  // ------------------------------------------------ library: search, sort, filters

  type Sort = 'added' | 'title' | 'artist'
  const SORTS: { key: Sort; label: string }[] = [
    { key: 'added', label: 'Date added' },
    { key: 'title', label: 'Title' },
    { key: 'artist', label: 'Artist' },
  ]
  const savedSort = localStorage.getItem('vtt.sort')
  let sort = $state<Sort>(SORTS.some((s) => s.key === savedSort) ? (savedSort as Sort) : 'added')
  $effect(() => localStorage.setItem('vtt.sort', sort))
  let query = $state('')
  let favoritesOnly = $state(false)
  let tagFilter = $state<string | null>(null)

  const tags = $derived(allTags(library.songs))
  // a tag removed from every song can't stay selected
  $effect(() => {
    if (tagFilter && library.loaded && !tags.includes(tagFilter)) tagFilter = null
  })

  const fold = (s: string) => s.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase()
  const artist = (s: Song) => s.music || s.uploader || ''
  const collator = new Intl.Collator(undefined, { sensitivity: 'base', numeric: true })

  const shown = $derived.by(() => {
    const words = fold(query).split(/\s+/).filter(Boolean)
    const list = library.songs.filter((s) => {
      if (favoritesOnly && !s.favorite) return false
      if (tagFilter && !(s.tags ?? []).includes(tagFilter)) return false
      if (!words.length) return true
      const hay = fold([s.title, s.music, s.arranged, s.uploader, s.video_title, ...(s.tags ?? [])].join(' '))
      return words.every((w) => hay.includes(w))
    })
    const byTitle = (a: Song, b: Song) => collator.compare(a.title, b.title)
    if (sort === 'title') list.sort(byTitle)
    else if (sort === 'artist') list.sort((a, b) => collator.compare(artist(a), artist(b)) || byTitle(a, b))
    else list.sort((a, b) => (b.added ?? 0) - (a.added ?? 0))
    return list
  })
  const filtering = $derived(!!query.trim() || favoritesOnly || !!tagFilter)

  function clearFilters() {
    query = ''
    favoritesOnly = false
    tagFilter = null
  }

  async function toggleFavorite(s: Song) {
    await setLibrary(s.id, { favorite: !s.favorite, tags: s.tags ?? [] })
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

  <form onsubmit={submit} class="glass mx-auto mt-9 flex max-w-2xl items-center gap-2 p-2 shadow-2xl shadow-black/40 focus-within:border-amber-400/40">
    <input
      bind:value={url}
      placeholder="https://www.youtube.com/watch?v=…"
      class="min-w-0 flex-1 bg-transparent px-3 py-2.5 text-base outline-none placeholder:text-stone-600"
      autocomplete="off"
      spellcheck="false"
    />
    <button class="btn-primary py-2.5" disabled={!valid || busy}>
      {#if busy}<Loader2 size={16} class="animate-spin" /> Working…{:else}Make tab <ArrowRight size={16} />{/if}
    </button>
  </form>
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

<section class="mt-14">
  <div class="mb-4 flex items-end justify-between">
    <h2 class="text-lg font-semibold">Your tabs</h2>
    <span class="text-sm text-stone-500">
      {#if filtering}{shown.length} of {/if}{library.songs.length} songs
    </span>
  </div>
  {#if library.songs.length > 0}
    <div class="mb-4 flex flex-col gap-3">
      <div class="flex flex-wrap items-center gap-2">
        <label class="glass flex min-w-0 flex-1 items-center gap-2 px-3 py-2 focus-within:border-amber-400/40">
          <Search size={15} class="shrink-0 text-stone-500" />
          <input
            bind:value={query}
            type="search"
            placeholder="Search title, artist, uploader, tag…"
            class="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-stone-600"
            autocomplete="off"
            spellcheck="false"
          />
        </label>
        <button
          class="btn-ghost py-2 {favoritesOnly ? 'border-amber-400/50 text-amber-300' : ''}"
          aria-pressed={favoritesOnly}
          onclick={() => (favoritesOnly = !favoritesOnly)}
          title="Show favorites only"
        >
          <Star size={15} fill={favoritesOnly ? 'currentColor' : 'none'} /> Favorites
        </button>
        <label class="btn-ghost py-2">
          <span class="text-stone-500">Sort</span>
          <select bind:value={sort} class="bg-transparent outline-none [&>option]:bg-stone-900">
            {#each SORTS as o}<option value={o.key}>{o.label}</option>{/each}
          </select>
        </label>
      </div>
      {#if tags.length > 0}
        <div class="flex flex-wrap items-center gap-1.5 text-xs">
          {#each tags as t}
            <button
              class="rounded-full border px-2.5 py-0.5 transition {tagFilter === t ? 'border-amber-400/60 bg-amber-400/15 text-amber-200' : 'border-white/10 bg-white/5 text-stone-400 hover:text-stone-200'}"
              aria-pressed={tagFilter === t}
              onclick={() => (tagFilter = tagFilter === t ? null : t)}
            >#{t}</button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
  {#if library.loaded && library.songs.length === 0}
    <div class="glass grid place-items-center gap-2 py-14 text-stone-500">
      <FileMusic size={28} />
      Nothing yet: paste a link above.
    </div>
  {/if}
  {#if library.songs.length > 0 && shown.length === 0}
    <div class="glass grid place-items-center gap-3 py-12 text-stone-500">
      No song matches.
      <button class="btn-ghost py-1.5 text-xs" onclick={clearFilters}><X size={14} /> Clear filters</button>
    </div>
  {/if}
  <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
    {#each shown as s (s.id)}
      <div class="relative">
      <button
        class="glass group block size-full overflow-hidden text-left transition hover:-translate-y-0.5 hover:border-white/20 hover:shadow-xl hover:shadow-black/40"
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
        {#if s.tags?.length}
          <div class="flex flex-wrap gap-1 px-4 pb-3 -mt-1 text-[11px] text-stone-400">
            {#each s.tags as t}<span class="rounded-full border border-white/10 bg-white/5 px-2 py-px">#{t}</span>{/each}
          </div>
        {/if}
      </button>
      <button
        class="absolute top-3 left-3 grid size-8 place-items-center rounded-full bg-stone-950/60 backdrop-blur transition hover:bg-stone-950/80 {s.favorite ? 'text-amber-300' : 'text-stone-400 hover:text-stone-200'}"
        aria-pressed={s.favorite}
        title={s.favorite ? 'Remove from favorites' : 'Add to favorites'}
        onclick={() => toggleFavorite(s)}
      >
        <Star size={15} fill={s.favorite ? 'currentColor' : 'none'} />
      </button>
      </div>
    {/each}
  </div>
</section>
