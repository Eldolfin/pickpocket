<script lang="ts">
  import { Archive, ArrowRight, Clock, Eye, FileMusic, Layers, ListPlus, Loader2, Search, Star, ThumbsUp, TriangleAlert, Upload, X } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { api, exportUrl, fmtCount, fmtTime, type Song } from './api'
  import ChannelAvatar from './ChannelAvatar.svelte'
  import HeroEye from './HeroEye.svelte'
  import JobProgress from './JobProgress.svelte'
  import { prefetchSong, prefetchWhenIdle } from './prefetch'
  import Queue from './Queue.svelte'
  import { allTags, go, isPlaylist, isVideo, job, library, queue, refreshLibrary, setLibrary, submit } from './state.svelte'

  let url = $state('')
  let wholePlaylist = $state(false)
  // several links, one per line (or separated by spaces)
  const urls = $derived(url.split(/\s+/).filter(Boolean))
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

  // ------------------------------------------------ library: search, sort, filters

  type Sort = 'added' | 'title' | 'artist' | 'views' | 'likes'
  const SORTS: { key: Sort; label: string }[] = [
    { key: 'added', label: 'Date added' },
    { key: 'title', label: 'Title' },
    { key: 'artist', label: 'Artist' },
    { key: 'views', label: 'Views' },
    { key: 'likes', label: 'Likes' },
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

  // the first songs shown are the likeliest to be opened: load them while idle, once
  let warmed = false
  $effect(() => {
    if (warmed || !library.loaded || shown.length === 0) return
    warmed = true
    prefetchWhenIdle(shown.filter((s) => s.status !== 'error' && !s.running).slice(0, 6).map((s) => s.id))
  })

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
    else if (sort === 'views' || sort === 'likes') {
      // most first, unknown last
      const key = sort
      list.sort((a, b) => (b.youtube?.[key] ?? -1) - (a.youtube?.[key] ?? -1) || byTitle(a, b))
    } else list.sort((a, b) => (b.added ?? 0) - (a.added ?? 0))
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

  let importInput: HTMLInputElement
  let importing = $state(false)
  let importNote = $state<{ ok: boolean; text: string } | null>(null)

  async function importZip(e: Event) {
    const input = e.currentTarget as HTMLInputElement
    const zip = input.files?.[0]
    input.value = ''
    if (!zip) return
    importing = true
    importNote = null
    try {
      let res = await api.import(zip)
      if (res.skipped.length && confirm(`Already in your library: ${res.skipped.join(', ')}. Replace with the imported version?`)) {
        const again = await api.import(zip, true)
        res = { imported: [...res.imported, ...again.imported], skipped: again.skipped }
      }
      const n = res.imported.length
      importNote = {
        ok: true,
        text: `Imported ${n} song${n === 1 ? '' : 's'}` + (res.skipped.length ? `, skipped ${res.skipped.length}` : ''),
      }
      await refreshLibrary()
    } catch (err) {
      importNote = { ok: false, text: (err as Error).message }
    } finally {
      importing = false
    }
  }

  const examples = [
    { title: 'The Winner Takes It All', url: 'https://www.youtube.com/watch?v=K643ZIiG-18' },
    { title: 'Nothing Else Matters', url: 'https://www.youtube.com/watch?v=TFFwfZXMnS0' },
    { title: 'Beautiful in White', url: 'https://www.youtube.com/watch?v=DzH7sJITEMU' },
  ]
</script>

<section class="grid items-center gap-12 pt-12 pb-16 sm:pt-20 lg:grid-cols-[minmax(0,7fr)_minmax(0,5fr)]">
  <div>
    <h1 class="max-w-2xl text-3xl leading-[1.08] font-medium tracking-tight text-balance sm:text-5xl">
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
    <HeroEye excited={valid} />
  </figure>
</section>

{#if job.stage}
  <JobProgress />
{/if}
{#if others || queue.updates?.pending}
  <Queue />
{/if}

<section class="mt-16">
  <div class="mb-4 flex flex-wrap items-baseline justify-between gap-3">
    <h2 class="text-lg font-medium">Your tabs</h2>
    <div class="flex items-center gap-2">
      {#if importNote}
        <span class="text-xs {importNote.ok ? 'text-fg-2' : 'text-negative'}" role="status">{importNote.text}</span>
      {/if}
      <span class="mr-2 font-mono text-xs text-fg-3 tabular-nums">{#if filtering}{shown.length} of {/if}{library.songs.length} songs</span>
      <input bind:this={importInput} type="file" accept=".zip,application/zip" class="hidden" onchange={importZip} />
      <button class="btn-ghost h-8 px-3 text-xs" onclick={() => importInput.click()} disabled={importing} title="Add songs from a backup zip">
        {#if importing}<Loader2 size={14} class="animate-spin text-fg-2" />{:else}<Upload size={14} class="text-fg-2" />{/if} Import
      </button>
      {#if library.songs.length}
        <a class="btn-ghost h-8 px-3 text-xs" href={exportUrl()} title="Back up the whole library (zip, without the videos)"><Archive size={14} class="text-fg-2" /> Export all</a>
      {/if}
    </div>
  </div>
  {#if library.songs.length > 0}
    <div class="mb-4 flex flex-col gap-3">
      <div class="flex flex-wrap items-center gap-2">
        <label class="flex h-9 min-w-0 flex-1 items-center gap-2 rounded-lg border border-fg/8 bg-surface px-3 transition-colors duration-150 ease-out focus-within:border-accent/40">
          <Search size={16} class="shrink-0 text-fg-3" />
          <input
            bind:value={query}
            type="search"
            aria-label="Search the library"
            placeholder="Search title, artist, uploader, tag"
            class="min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-fg-3 focus-visible:outline-none"
            autocomplete="off"
            spellcheck="false"
          />
        </label>
        <button
          class="btn-ghost {favoritesOnly ? 'text-accent' : ''}"
          aria-pressed={favoritesOnly}
          onclick={() => (favoritesOnly = !favoritesOnly)}
          title="Show favorites only"
        >
          <Star size={16} fill={favoritesOnly ? 'currentColor' : 'none'} /> Favorites
        </button>
        <label class="btn-ghost">
          <span class="font-normal text-fg-3">Sort</span>
          <select bind:value={sort} aria-label="Sort by" class="bg-transparent outline-none focus-visible:outline-none [&>option]:bg-raised">
            {#each SORTS as o}<option value={o.key}>{o.label}</option>{/each}
          </select>
        </label>
      </div>
      {#if tags.length > 0}
        <div class="flex flex-wrap items-center gap-1.5 text-xs">
          {#each tags as t}
            <button
              class="inline-flex h-6 items-center rounded-md border px-2 transition-colors duration-150 ease-out {tagFilter === t ? 'border-accent/40 bg-accent/10 text-accent' : 'border-fg/8 bg-raised text-fg-2 hover:bg-raised-hover hover:text-fg'}"
              aria-pressed={tagFilter === t}
              onclick={() => (tagFilter = tagFilter === t ? null : t)}
            >{t}</button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
  {#if library.loaded && library.songs.length === 0}
    <div class="panel grid place-items-center gap-3 py-16 text-sm text-fg-3">
      <FileMusic size={24} />
      Nothing yet, paste a link above
    </div>
  {/if}
  {#if library.songs.length > 0 && shown.length === 0}
    <div class="panel grid place-items-center gap-3 py-16 text-sm text-fg-3">
      No song matches
      <button class="btn-ghost" onclick={clearFilters}><X size={16} /> Clear filters</button>
    </div>
  {/if}
  <div class="grid grid-cols-1 gap-4 sm:grid-cols-2 lg:grid-cols-3">
    {#each shown as s (s.id)}
      <div class="relative">
        <button
          class="group block size-full overflow-hidden rounded-2xl border border-fg/8 bg-surface text-left transition-colors duration-150 ease-out hover:border-fg/16 hover:bg-raised"
          onclick={() => go(`#/song/${s.id}`)}
          onpointerenter={() => prefetchSong(s.id)}
          onfocus={() => prefetchSong(s.id)}
          ontouchstart={() => prefetchSong(s.id)}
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
            {#if s.youtube?.views != null || s.youtube?.likes != null}
              <span class="absolute bottom-3 left-3 inline-flex h-6 items-center gap-3 rounded-md bg-ink/85 px-2 font-mono text-xs text-fg tabular-nums">
                {#if s.youtube.views != null}<span class="inline-flex items-center gap-1.5" title="{s.youtube.views.toLocaleString()} views"><Eye size={12} class="text-fg-2" />{fmtCount(s.youtube.views)}</span>{/if}
                {#if s.youtube.likes != null}<span class="inline-flex items-center gap-1.5" title="{s.youtube.likes.toLocaleString()} likes"><ThumbsUp size={12} class="text-fg-2" />{fmtCount(s.youtube.likes)}</span>{/if}
              </span>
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
            {#if s.tags?.length}
              <div class="mt-3 flex flex-wrap gap-1 text-xs text-fg-2">
                {#each s.tags as t}<span class="inline-flex h-5 items-center rounded border border-fg/8 bg-raised px-1.5">{t}</span>{/each}
              </div>
            {/if}
          </div>
        </button>
        <button
          class="absolute top-3 left-3 grid size-7 place-items-center rounded-md bg-ink/85 transition-colors duration-150 ease-out {s.favorite ? 'text-accent' : 'text-fg-2 hover:text-fg'}"
          aria-pressed={s.favorite}
          aria-label={s.favorite ? 'Remove from favorites' : 'Add to favorites'}
          title={s.favorite ? 'Remove from favorites' : 'Add to favorites'}
          onclick={() => toggleFavorite(s)}
        >
          <Star size={14} fill={s.favorite ? 'currentColor' : 'none'} />
        </button>
      </div>
    {/each}
  </div>
</section>
