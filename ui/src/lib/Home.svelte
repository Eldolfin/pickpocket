<script lang="ts">
  import { Archive, ArrowRight, Clock, FileMusic, Layers, Loader2, Sparkles, TriangleAlert, Upload } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { api, exportUrl, fmtTime } from './api'
  import JobProgress from './JobProgress.svelte'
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
    <div class="flex items-center gap-2">
      {#if importNote}
        <span class="text-xs {importNote.ok ? 'text-stone-400' : 'text-rose-300'}">{importNote.text}</span>
      {/if}
      <span class="mr-2 text-sm text-stone-500">{library.songs.length} songs</span>
      <input bind:this={importInput} type="file" accept=".zip,application/zip" class="hidden" onchange={importZip} />
      <button class="btn-ghost px-2.5 py-1.5 text-xs" onclick={() => importInput.click()} disabled={importing} title="Add songs from a backup zip">
        {#if importing}<Loader2 size={14} class="animate-spin" />{:else}<Upload size={14} />{/if} Import
      </button>
      {#if library.songs.length}
        <a class="btn-ghost px-2.5 py-1.5 text-xs" href={exportUrl()} title="Back up the whole library (zip, without the videos)"><Archive size={14} /> Export all</a>
      {/if}
    </div>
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
