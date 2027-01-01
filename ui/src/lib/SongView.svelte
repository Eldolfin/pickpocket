<script lang="ts">
  import { AudioLines, Archive, CalendarDays, Download, ExternalLink, Eye, FileText, Fullscreen, History as HistoryIcon, Layers, Loader2, MessageSquare, Pencil, RefreshCw, RotateCcw, Star, ThumbsUp, Trash2, TriangleAlert, X } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import { fade } from 'svelte/transition'
  import { openPalette, registerActions, shortcutHint } from './actions.svelte'
  import { api, exportUrl, fmtCount, fmtTime, TUNINGS, type SongDetail, type SongMeta } from './api'
  import BarNav from './BarNav.svelte'
  import ChannelAvatar from './ChannelAvatar.svelte'
  import Editor from './Editor.svelte'
  import Fretboard from './Fretboard.svelte'
  import History from './History.svelte'
  import PagesView from './PagesView.svelte'
  import { dropSong, sheetKey, takeSong } from './prefetch'
  import { player as synth } from './playback.svelte'
  import { YouTubePlayer } from './player.svelte'
  import { faster, nextSection, previousSection, sectionPlayings, sectionStarts, slower, toggleLoop } from './practice'
  import SheetPreview from './SheetPreview.svelte'
  import TagEditor from './TagEditor.svelte'
  import Teleprompter from './Teleprompter.svelte'
  import SyncCheck from './SyncCheck.svelte'
  import TabPlayer from './TabPlayer.svelte'
  import VideoAbout from './VideoAbout.svelte'
  import VideoPlayer from './VideoPlayer.svelte'
  import { allTags, go, library, refreshLibrary, setLibrary, startJob } from './state.svelte'

  let { id, tab, page = null }: { id: string; tab: string; page?: number | null } = $props()
  let song = $state<SongDetail | null>(null)
  let error = $state<string | null>(null)
  let editingMeta = $state(false)
  let prompter = $state(false) // the fullscreen teleprompter
  let meta = $state<SongMeta>({ title: '', music: '', arranged: '', tempo: null, time: '4/4', tuning: 'standard', capo: 0 })
  const player = new YouTubePlayer()
  // the synth follows this video (every view of the song shares both)
  $effect(() => synth.follow(player, song?.timings ?? []))
  $effect(() =>
    registerActions([
      {
        id: 'debug.synthWithVideo',
        group: 'Debug',
        label: synth.withVideo ? 'Debug: stop playing the synth along with the video' : 'Debug: play the synth along with the video (locked to its clock)',
        keys: [],
        keywords: 'sync synth video lock',
        run: () => synth.setWithVideo(!synth.withVideo),
      },
    ]),
  )

  let first = true
  async function load() {
    try {
      // the first load can come from a prefetch (hover in the library)
      song = await (first ? takeSong(id) : api.song(id))
      first = false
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
  onMount(() => {
    load()
    if (!library.loaded) refreshLibrary() // for tag suggestions
  })

  /** Hide the notice of a newer reading of the video (the tab stays as it is). */
  async function dismissReading() {
    if (!song) return
    song.newer_reading = null
    await api.dismissReading(id).catch(() => {})
  }

  async function saveLibrary(lib: { favorite: boolean; tags: string[] }) {
    if (!song) return
    try {
      Object.assign(song, await setLibrary(id, lib))
    } catch (e) {
      error = (e as Error).message
    }
  }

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
    if (res.error) error = res.error
  }

  async function remove() {
    if (!confirm(`Delete "${song?.title}" and all its files?`)) return
    await api.remove(id)
    await refreshLibrary()
    go('#/')
  }

  async function rerun() {
    if (!song || !confirm('Process the video again? The current tab is kept in its history.')) return
    await startJob(song.url, true)
    go('#/')
  }

  // practice shortcuts, on the tabs with the video (bluetooth page turners send arrow or page keys)
  const timings = $derived(song?.timings ?? [])
  const starts = $derived(song ? sectionStarts(song.tab, timings) : [])
  $effect(() => {
    const video = () => song != null && tab !== 'history'
    const practice = 'Practice'
    return registerActions([
      { id: 'video.toggle', group: practice, label: 'Play / pause the video', keys: ['Space'], enabled: video, run: () => player.togglePlay() },
      { id: 'video.prevSection', group: practice, label: 'Previous section', keys: ['ArrowLeft', 'PageUp'], enabled: () => video() && starts.length > 0, run: () => previousSection(player, starts) },
      { id: 'video.nextSection', group: practice, label: 'Next section', keys: ['ArrowRight', 'PageDown'], enabled: () => video() && starts.length > 0, run: () => nextSection(player, starts) },
      { id: 'video.loop', group: practice, label: 'Loop the current bar / stop looping', keys: ['l'], enabled: () => video() && (player.loop != null || timings.length > 0), run: () => toggleLoop(player, timings) },
      { id: 'video.slower', group: practice, label: 'Slower', keys: ['-'], enabled: video, run: () => slower(player) },
      { id: 'video.faster', group: practice, label: 'Faster', keys: ['+', '='], enabled: video, run: () => faster(player) },
      {
        id: 'video.section',
        group: practice,
        label: 'Jump to a section…',
        keywords: 'go to part seek',
        keys: [],
        placeholder: 'Search the sections of this song',
        enabled: () => video() && starts.length > 0,
        run: () => openPalette('video.section'),
        choices: () =>
          song
            ? sectionPlayings(song.tab, timings).map((s, i) => ({
                id: String(i),
                label: s.time > 1 ? `${s.name} (${ordinal(s.time)} time)` : s.name,
                hint: `bar ${s.bar} · ${fmtTime(s.start)}`,
                run: () => player.seek(s.start),
              }))
            : [],
      },
    ])
  })
  const ordinal = (n: number) => `${n}${n % 10 === 1 && n % 100 !== 11 ? 'st' : n % 10 === 2 && n % 100 !== 12 ? 'nd' : n % 10 === 3 && n % 100 !== 13 ? 'rd' : 'th'}`

  $effect(() =>
    registerActions([
      { id: 'song.pdf', group: 'Song', label: 'Download the PDF', keys: [], keywords: 'sheet print export', enabled: () => !!song?.has_pdf, run: () => location.assign(`/api/songs/${id}/download`) },
      { id: 'song.rerun', group: 'Song', label: 'Re-run: process the video again', keys: [], keywords: 'rerun redo retry ocr', enabled: () => song != null, run: rerun },
      ...tabs.map((t) => ({ id: `song.tab.${t.key}`, group: 'Song', label: `Show the ${t.label.toLowerCase()} tab`, keys: [], enabled: () => song != null && tab !== t.key, run: () => go(`#/song/${id}/${t.key}`) })),
    ]),
  )

  function openPrompter() {
    // it follows the video player of the tab below it (the history tab has none)
    if (tab === 'history') go(`#/song/${id}/sheet`)
    prompter = true
  }
  $effect(() =>
    registerActions([
      { id: 'song.teleprompter', group: 'Practice', label: 'Teleprompter (fullscreen sheet)', keys: ['t'], enabled: () => song != null && !prompter, run: openPrompter },
    ]),
  )

  const channel = $derived(song ? song.channel || song.uploader : '')
  const yt = $derived(song?.youtube)
  const uploaded = $derived(yt?.uploaded ? new Date(`${yt.uploaded}T00:00:00`).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' }) : '')

  const tabs = [
    { key: 'sheet', label: 'Sheet', icon: FileText },
    { key: 'edit', label: 'Edit', icon: Pencil },
    { key: 'pages', label: 'Pages', icon: Layers },
    { key: 'history', label: 'History', icon: HistoryIcon },
  ]
</script>

{#if error && !song}
  <div class="panel p-8 text-sm text-negative">{error}</div>
{:else if !song}
  <div class="grid place-items-center py-24 text-fg-3"><Loader2 size={20} class="animate-spin" /></div>
{:else}
  <div in:fade={{ duration: 150 }}>
    <!-- header -->
    <section class="panel p-4 sm:p-5">
      <div class="flex flex-col gap-5 sm:flex-row sm:items-center">
        <img src={song.thumbnail} alt="" class="w-32 rounded-lg sm:w-40" />
        <div class="min-w-0 flex-1">
          {#if editingMeta}
            <form class="grid gap-2" onsubmit={(e) => { e.preventDefault(); saveMeta() }}>
              <input bind:value={meta.title} aria-label="Title" class="h-10 rounded-lg border border-fg/8 bg-ink px-3 text-lg font-medium outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none" placeholder="Title" />
              <input bind:value={meta.music} aria-label="Artist" class="h-9 rounded-lg border border-fg/8 bg-ink px-3 text-sm outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none" placeholder="Artist" />
              <input bind:value={meta.arranged} aria-label="Arranged by" class="h-9 rounded-lg border border-fg/8 bg-ink px-3 text-sm outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none" placeholder="Arranged by" />
              <div class="flex flex-wrap gap-x-4 gap-y-2 text-sm">
                <label class="flex items-center gap-2 text-fg-2">Tempo <input type="number" min="1" max="999" bind:value={meta.tempo} class="h-9 w-20 rounded-lg px-2 border border-fg/8 bg-ink text-fg outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none" placeholder="bpm" /></label>
                <label class="flex items-center gap-2 text-fg-2">Time <input bind:value={meta.time} class="h-9 w-16 rounded-lg px-2 border border-fg/8 bg-ink text-fg outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none" placeholder="4/4" pattern={'\\d+\\s*/\\s*\\d+'} title="Time signature, e.g. 3/4" /></label>
                <label class="flex items-center gap-2 text-fg-2">Tuning
                  <select bind:value={meta.tuning} class="h-9 rounded-lg px-2 border border-fg/8 bg-ink text-fg outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none">
                    {#each TUNINGS as t}<option value={t.key} class="bg-surface">{t.label}</option>{/each}
                  </select>
                </label>
                <label class="flex items-center gap-2 text-fg-2">Capo <input type="number" min="0" max="24" bind:value={meta.capo} class="h-9 w-16 rounded-lg px-2 border border-fg/8 bg-ink text-fg outline-none transition-colors duration-150 ease-out focus:border-accent/50 focus-visible:outline-none" /></label>
              </div>
              <div class="mt-1 flex gap-2"><button class="btn-primary">Save</button><button type="button" class="btn-ghost" onclick={() => (editingMeta = false)}>Cancel</button></div>
            </form>
          {:else}
            <button class="group rounded-lg text-left" onclick={() => (editingMeta = true)} title="Edit title, credits and sheet header">
              <h1 class="text-2xl font-medium sm:text-3xl">{song.title} <Pencil size={16} class="inline text-fg-3 transition-opacity duration-150 ease-out pointer-fine:opacity-0 pointer-fine:group-hover:opacity-100" /></h1>
              <div class="mt-1 text-fg-2">{song.music}</div>
              <div class="mt-1 truncate text-sm text-fg-3">Arranged by {song.arranged}</div>
              <div class="mt-1 text-sm text-fg-3 tabular-nums">
                {song.tempo ? `♩ = ${song.tempo} · ` : ''}{song.time || '4/4'} · {TUNINGS.find((t) => t.key === (song?.tuning || 'standard'))?.label ?? song.tuning}{song.capo ? ` · Capo ${song.capo}` : ''}
              </div>
            </button>
          {/if}
          {#if channel}
            <svelte:element
              this={song.channel_url ? 'a' : 'div'}
              href={song.channel_url || undefined}
              target={song.channel_url ? '_blank' : undefined}
              rel={song.channel_url ? 'noreferrer' : undefined}
              class="mt-3 inline-flex max-w-full items-center gap-2 rounded-md text-sm text-fg-2 transition-colors duration-150 ease-out {song.channel_url ? 'hover:text-fg' : ''}"
              title="YouTube channel"
            >
              <ChannelAvatar src={song.avatar} name={channel} size={24} />
              <span class="truncate">{channel}</span>
              {#if yt?.followers != null}<span class="shrink-0 text-fg-3"><span class="font-mono tabular-nums">{fmtCount(yt.followers)}</span> subscribers</span>{/if}
            </svelte:element>
          {/if}
          {#if yt && (yt.views != null || yt.likes != null || yt.comments != null || uploaded)}
            <div class="mt-2 flex flex-wrap items-center gap-x-4 gap-y-1 text-xs text-fg-3">
              {#if yt.views != null}<span class="inline-flex items-center gap-1.5" title="{yt.views.toLocaleString()} views"><Eye size={14} /><span><span class="font-mono tabular-nums">{fmtCount(yt.views)}</span> views</span></span>{/if}
              {#if yt.likes != null}<span class="inline-flex items-center gap-1.5" title="{yt.likes.toLocaleString()} likes"><ThumbsUp size={14} /><span><span class="font-mono tabular-nums">{fmtCount(yt.likes)}</span> likes</span></span>{/if}
              {#if yt.comments != null}<span class="inline-flex items-center gap-1.5" title="{yt.comments.toLocaleString()} comments"><MessageSquare size={14} /><span><span class="font-mono tabular-nums">{fmtCount(yt.comments)}</span> comments</span></span>{/if}
              {#if uploaded}<span class="inline-flex items-center gap-1.5" title="Uploaded on YouTube"><CalendarDays size={14} />{uploaded}</span>{/if}
            </div>
          {/if}
          <div class="mt-3 flex flex-wrap items-center gap-2">
            <button
              class="inline-flex h-6 items-center gap-1.5 rounded-md border px-2 text-xs transition-colors duration-150 ease-out {song.favorite ? 'border-accent/40 bg-accent/10 text-accent' : 'border-fg/8 bg-raised text-fg-2 hover:bg-raised-hover hover:text-fg'}"
              aria-pressed={song.favorite}
              onclick={() => saveLibrary({ favorite: !song!.favorite, tags: song!.tags ?? [] })}
              title={song.favorite ? 'Remove from favorites' : 'Add to favorites'}
            >
              <Star size={12} fill={song.favorite ? 'currentColor' : 'none'} /> {song.favorite ? 'Favorite' : 'Add to favorites'}
            </button>
            <TagEditor
              tags={song.tags ?? []}
              suggestions={allTags(library.songs)}
              onchange={(tags) => saveLibrary({ favorite: song!.favorite, tags })}
            />
          </div>
        </div>
        <div class="flex flex-wrap gap-2 sm:flex-col sm:items-stretch">
          <a class="btn-primary flex-1 justify-center sm:flex-none" href={`/api/songs/${id}/download`}><Download size={16} /> PDF</a>
          <a class="btn-ghost flex-1 justify-center sm:flex-none" href={song.url} target="_blank" rel="noreferrer"><ExternalLink size={16} class="text-fg-2" /> YouTube</a>
        </div>
      </div>
    </section>

    {#if song.newer_reading}
      <div class="mt-4 flex flex-wrap items-center gap-x-3 gap-y-2 rounded-xl border border-accent/25 bg-accent/8 p-3 text-sm text-fg">
        <RefreshCw size={16} class="shrink-0 text-accent" />
        <span class="min-w-0 flex-1">A newer reading of the video is available. Your edited tab stays current; compare them in the history.</span>
        <button class="btn-ghost h-8 px-3 text-xs" onclick={() => go(`#/song/${id}/history`)}><HistoryIcon size={14} class="text-fg-2" /> Compare</button>
        <button class="grid size-8 place-items-center rounded-lg text-fg-3 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg" title="Dismiss" aria-label="Dismiss" onclick={dismissReading}><X size={16} /></button>
      </div>
    {/if}
    {#each song.warnings ?? [] as w}
      <div class="mt-4 flex items-start gap-2 rounded-xl border border-accent/25 bg-accent/8 p-3 text-sm text-fg"><TriangleAlert size={16} class="mt-0.5 shrink-0 text-accent" />{w}</div>
    {/each}
    {#if error}
      <div class="mt-4 flex items-start gap-2 rounded-xl border border-negative/30 bg-negative/10 p-3 text-sm text-fg"><TriangleAlert size={16} class="mt-0.5 shrink-0 text-negative" /><pre class="whitespace-pre-wrap">{error}</pre></div>
    {/if}

    <!-- tabs -->
    <nav class="mt-6 flex items-center gap-1 border-b border-fg/8">
      <div class="-mb-px flex min-w-0 flex-1 overflow-x-auto">
      {#each tabs as t}
        <button
          class="inline-flex h-10 shrink-0 items-center gap-2 border-b-2 px-3 text-sm pointer-coarse:h-11 sm:px-4 transition-colors duration-150 ease-out {tab === t.key ? 'border-accent text-fg' : 'border-transparent text-fg-3 hover:text-fg-2'}"
          onclick={() => go(`#/song/${id}/${t.key}`)}
        >
          <t.icon size={16} />{t.label}
        </button>
      {/each}
      </div>
      <div class="flex shrink-0 gap-2 pb-2">
        <button
          class={['btn-ghost h-8 px-3 text-xs', synth.withVideo && 'border-accent/50 text-accent']}
          onclick={() => {
            synth.setWithVideo(!synth.withVideo)
            if (synth.withVideo) go(`#/song/${id}/sheet`)
          }}
          title="Play the video and the synth together to check the timings"
          aria-pressed={synth.withVideo}><AudioLines size={14} class="text-fg-2" /> <span class="hidden sm:inline">Sync check</span></button>
        <button class="btn-ghost h-8 px-3 text-xs" onclick={openPrompter} title={`Fullscreen sheet in large type that follows the video or synth${shortcutHint('song.teleprompter')}`} aria-label="Teleprompter"><Fullscreen size={14} class="text-fg-2" /> <span class="hidden sm:inline">Teleprompter</span></button>
        <a class="btn-ghost h-8 px-3 text-xs" href={exportUrl(id)} title="Back up this song (zip, without the video)" aria-label="Export"><Archive size={14} class="text-fg-2" /> <span class="hidden sm:inline">Export</span></a>
        <button class="btn-ghost h-8 px-3 text-xs" onclick={rerun} title="Process the video again" aria-label="Re-run"><RotateCcw size={14} class="text-fg-2" /> <span class="hidden sm:inline">Re-run</span></button>
        <button class="btn-ghost h-8 px-2.5 text-xs hover:border-negative/40 hover:text-negative" onclick={remove} title="Delete" aria-label="Delete"><Trash2 size={14} /></button>
      </div>
    </nav>

    <div class="mt-6">
      {#if tab === 'edit'}
        <Editor {song} {page} {player} onSaved={() => { dropSong(id); load() }} />
      {:else if tab === 'pages'}
        <PagesView {song} {player} />
      {:else if tab === 'history'}
        <History {song} onRestored={() => { dropSong(id); load() }} />
      {:else if synth.withVideo}
        <div class="mb-5 grid scroll-mt-3 items-start gap-5 lg:grid-cols-2" {@attach (el: HTMLElement) => el.scrollIntoView({ behavior: 'smooth' })}>
          <div><VideoPlayer {id} {player} /></div>
          <SyncCheck {id} timings={song.timings ?? []} video={player} />
        </div>
        <TabPlayer text={song.tab} showTab />
      {:else}
        <div class="mb-5"><TabPlayer text={song.tab} showTab /></div>
        <div class="grid gap-5 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
          <div class="lg:sticky lg:top-5 lg:max-h-[calc(100vh-2.5rem)] lg:self-start lg:overflow-y-auto">
            <VideoPlayer {id} {player} />
            <div class="mt-3"><Fretboard timings={song.timings ?? []} video={player} tuning={song.tuning} capo={song.capo} /></div>
            {#if song.youtube?.description || song.comments?.length}
              <div class="mt-3"><VideoAbout youtube={song.youtube} comments={song.comments} duration={song.duration} {player} /></div>
            {/if}
            <div class="mt-3"><BarNav text={song.tab} timings={song.timings ?? []} {player} /></div>
          </div>
          <SheetPreview song={id} pages={song.preview} version={sheetKey(song)} />
        </div>
      {/if}
    </div>
  </div>
  {#if prompter}
    <Teleprompter text={song.tab} timings={song.timings ?? []} {player} onclose={() => (prompter = false)} />
  {/if}
{/if}
