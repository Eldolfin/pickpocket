<script lang="ts">
  import { Download, ExternalLink, FileText, Layers, Loader2, Pencil, RotateCcw, Trash2, TriangleAlert } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { fade } from 'svelte/transition'
  import { api, TUNINGS, type SongDetail, type SongMeta } from './api'
  import BarNav from './BarNav.svelte'
  import Editor from './Editor.svelte'
  import PagesView from './PagesView.svelte'
  import { YouTubePlayer } from './player.svelte'
  import SheetPreview from './SheetPreview.svelte'
  import VideoPlayer from './VideoPlayer.svelte'
  import { go, refreshLibrary, startJob } from './state.svelte'

  let { id, tab }: { id: string; tab: string } = $props()
  let song = $state<SongDetail | null>(null)
  let error = $state<string | null>(null)
  let version = $state(Date.now()) // busts the PDF cache after a rebuild
  let editingMeta = $state(false)
  let meta = $state<SongMeta>({ title: '', music: '', arranged: '', tempo: null, time: '4/4', tuning: 'standard', capo: 0 })
  const player = new YouTubePlayer()

  async function load() {
    try {
      song = await api.song(id)
      meta = {
        title: song.title,
        music: song.music,
        arranged: song.arranged,
        tempo: song.tempo ?? null,
        time: song.time || '4/4',
        tuning: song.tuning || 'standard',
        capo: song.capo ?? 0,
      }
    } catch (e) {
      error = (e as Error).message
    }
  }
  onMount(load)

  async function saveMeta() {
    const tempo = Number(meta.tempo)
    const capo = Number(meta.capo)
    const res = await api.saveMeta(id, {
      ...meta,
      tempo: meta.tempo != null && Number.isInteger(tempo) && tempo > 0 ? tempo : null,
      capo: Number.isInteger(capo) && capo > 0 ? capo : 0,
    })
    editingMeta = false
    await load()
    version = Date.now()
    if (res.error) error = res.error
  }

  async function remove() {
    if (!confirm(`Delete "${song?.title}" and all its files?`)) return
    await api.remove(id)
    await refreshLibrary()
    go('#/')
  }

  async function rerun() {
    if (!song || !confirm('Process the video again? Manual edits to the tab will be lost.')) return
    await startJob(song.url, true)
    go('#/')
  }

  const tabs = [
    { key: 'sheet', label: 'Sheet', icon: FileText },
    { key: 'edit', label: 'Edit', icon: Pencil },
    { key: 'pages', label: 'Pages', icon: Layers },
  ]
</script>

{#if error && !song}
  <div class="glass p-8 text-rose-300">{error}</div>
{:else if !song}
  <div class="grid place-items-center py-24 text-stone-500"><Loader2 class="animate-spin" /></div>
{:else}
  <div in:fade={{ duration: 150 }}>
    <!-- header -->
    <section class="glass relative overflow-hidden p-5">
      <img src={song.thumbnail} alt="" class="absolute inset-0 size-full scale-110 object-cover opacity-15 blur-2xl" />
      <div class="relative flex flex-col gap-5 sm:flex-row sm:items-center">
        <img src={song.thumbnail} alt="" class="w-40 rounded-xl shadow-lg shadow-black/50" />
        <div class="min-w-0 flex-1">
          {#if editingMeta}
            <form class="grid gap-2" onsubmit={(e) => { e.preventDefault(); saveMeta() }}>
              <input bind:value={meta.title} class="rounded-lg bg-black/30 px-3 py-1.5 text-xl font-semibold outline-none ring-1 ring-white/10 focus:ring-amber-400/50" placeholder="Title" />
              <input bind:value={meta.music} class="rounded-lg bg-black/30 px-3 py-1.5 outline-none ring-1 ring-white/10 focus:ring-amber-400/50" placeholder="Artist" />
              <input bind:value={meta.arranged} class="rounded-lg bg-black/30 px-3 py-1.5 text-sm outline-none ring-1 ring-white/10 focus:ring-amber-400/50" placeholder="Arranged by" />
              <div class="flex flex-wrap gap-2 text-sm">
                <label class="flex items-center gap-1.5 text-stone-400">Tempo <input type="number" min="1" max="999" bind:value={meta.tempo} class="w-20 rounded-lg bg-black/30 px-2 py-1.5 text-stone-100 outline-none ring-1 ring-white/10 focus:ring-amber-400/50" placeholder="bpm" /></label>
                <label class="flex items-center gap-1.5 text-stone-400">Time <input bind:value={meta.time} class="w-16 rounded-lg bg-black/30 px-2 py-1.5 text-stone-100 outline-none ring-1 ring-white/10 focus:ring-amber-400/50" placeholder="4/4" pattern={'\\d+\\s*/\\s*\\d+'} title="Time signature, e.g. 3/4" /></label>
                <label class="flex items-center gap-1.5 text-stone-400">Tuning
                  <select bind:value={meta.tuning} class="rounded-lg bg-black/30 px-2 py-1.5 text-stone-100 outline-none ring-1 ring-white/10 focus:ring-amber-400/50">
                    {#each TUNINGS as t}<option value={t.key} class="bg-stone-900">{t.label}</option>{/each}
                  </select>
                </label>
                <label class="flex items-center gap-1.5 text-stone-400">Capo <input type="number" min="0" max="24" bind:value={meta.capo} class="w-16 rounded-lg bg-black/30 px-2 py-1.5 text-stone-100 outline-none ring-1 ring-white/10 focus:ring-amber-400/50" /></label>
              </div>
              <div class="flex gap-2"><button class="btn-primary">Save</button><button type="button" class="btn-ghost" onclick={() => (editingMeta = false)}>Cancel</button></div>
            </form>
          {:else}
            <button class="group text-left" onclick={() => (editingMeta = true)} title="Edit title, credits and sheet header">
              <h1 class="text-2xl font-semibold tracking-tight sm:text-3xl">{song.title} <Pencil size={16} class="inline opacity-0 transition group-hover:opacity-50" /></h1>
              <div class="mt-1 text-stone-400">{song.music}</div>
              <div class="mt-1 truncate text-xs text-stone-500">Arranged by {song.arranged}</div>
              <div class="mt-1 text-xs text-stone-500">
                {song.tempo ? `♩ = ${song.tempo} · ` : ''}{song.time || '4/4'} · {TUNINGS.find((t) => t.key === (song?.tuning || 'standard'))?.label ?? song.tuning}{song.capo ? ` · Capo ${song.capo}` : ''}
              </div>
            </button>
          {/if}
        </div>
        <div class="flex flex-wrap gap-2 sm:flex-col sm:items-stretch">
          <a class="btn-primary justify-center" href={`/api/songs/${id}/download`}><Download size={16} /> PDF</a>
          <a class="btn-ghost justify-center" href={song.url} target="_blank" rel="noreferrer"><ExternalLink size={15} /> YouTube</a>
        </div>
      </div>
    </section>

    {#each song.warnings ?? [] as w}
      <div class="mt-4 flex items-start gap-2 rounded-xl border border-amber-400/30 bg-amber-400/10 p-3 text-sm text-amber-200"><TriangleAlert size={16} class="mt-0.5 shrink-0" />{w}</div>
    {/each}
    {#if error}
      <div class="mt-4 flex items-start gap-2 rounded-xl border border-rose-500/30 bg-rose-500/10 p-3 text-sm text-rose-200"><TriangleAlert size={16} class="mt-0.5 shrink-0" /><pre class="whitespace-pre-wrap">{error}</pre></div>
    {/if}

    <!-- tabs -->
    <nav class="mt-6 flex items-center gap-1 border-b border-white/10">
      {#each tabs as t}
        <button
          class="-mb-px inline-flex items-center gap-2 border-b-2 px-4 py-2.5 text-sm transition {tab === t.key ? 'border-amber-400 text-stone-100' : 'border-transparent text-stone-500 hover:text-stone-300'}"
          onclick={() => go(`#/song/${id}/${t.key}`)}
        >
          <t.icon size={15} />{t.label}
        </button>
      {/each}
      <div class="ml-auto flex gap-1 pb-1.5">
        <button class="btn-ghost px-2.5 py-1.5 text-xs" onclick={rerun} title="Process the video again"><RotateCcw size={14} /> Re-run</button>
        <button class="btn-ghost px-2.5 py-1.5 text-xs hover:border-rose-500/40 hover:text-rose-300" onclick={remove} title="Delete"><Trash2 size={14} /></button>
      </div>
    </nav>

    <div class="mt-5">
      {#if tab === 'edit'}
        <Editor {song} {player} onSaved={() => { version = Date.now(); load() }} />
      {:else if tab === 'pages'}
        <PagesView {song} {player} />
      {:else}
        <div class="grid gap-5 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
          <div class="lg:sticky lg:top-5 lg:max-h-[calc(100vh-2.5rem)] lg:self-start lg:overflow-y-auto">
            <VideoPlayer {id} {player} />
            <p class="mt-3 mb-2 text-sm text-stone-500">Click a bar to play the video from there.</p>
            <BarNav text={song.tab} timings={song.timings ?? []} {player} />
          </div>
          <SheetPreview song={id} pages={song.preview} {version} />
        </div>
      {/if}
    </div>
  </div>
{/if}
