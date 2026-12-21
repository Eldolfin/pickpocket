<script lang="ts">
  import { Activity, Command, Keyboard, Library, Monitor, Moon, Sun } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import About from './lib/About.svelte'
  import { handleShortcut, openPalette, palette, registerActions, shortcutHint } from './lib/actions.svelte'
  import Home from './lib/Home.svelte'
  import Palette from './lib/Palette.svelte'
  import Shortcuts from './lib/Shortcuts.svelte'
  import SongView from './lib/SongView.svelte'
  import VersionBadge from './lib/VersionBadge.svelte'
  import { go, isPlaylist, isVideo, job, library, queue, refreshHealth, refreshLibrary, refreshQueue, refreshVersion, route, submit, system } from './lib/state.svelte'
  import { cycleTheme, setTheme, theme } from './lib/theme.svelte'

  const themeLabel = $derived({ system: 'Theme: system', light: 'Theme: light', dark: 'Theme: dark' }[theme.pref])
  const waiting = $derived(queue.jobs.filter((j) => j.status === 'queued').length)

  let showShortcuts = $state(false)
  $effect(() =>
    registerActions([
      { id: 'app.shortcuts', group: 'General', label: 'Show the keyboard shortcuts', keys: ['?'], run: () => (showShortcuts = !showShortcuts) },
      { id: 'app.palette', group: 'General', label: 'Command palette', keys: ['Mod+k'], inInputs: true, run: () => (palette.open ? (palette.open = false) : openPalette()) },
      {
        id: 'app.songs',
        group: 'Songs',
        label: 'Open a song…',
        keywords: 'search library find',
        keys: [],
        placeholder: 'Search your songs',
        run: () => openPalette('app.songs'),
        choices: () =>
          library.songs.map((s) => ({
            id: s.id,
            label: s.title,
            hint: s.music || s.uploader,
            keywords: [s.uploader, s.video_title, ...(s.tags ?? [])].join(' '),
            run: () => go(`#/song/${s.id}`),
          })),
      },
      {
        id: 'app.job',
        group: 'Songs',
        label: 'Make a tab from a YouTube link…',
        keywords: 'start job new add queue video playlist url',
        keys: [],
        placeholder: 'Paste a YouTube video or playlist link',
        run: () => openPalette('app.job'),
        choices: (query) => {
          const urls = query.split(/\s+/).filter(Boolean)
          if (!urls.length || !urls.every((u) => isVideo(u) || isPlaylist(u))) return []
          const label = urls.length > 1 ? `Make tabs from ${urls.length} links: ${query.trim()}` : `Make a tab from ${urls[0]}`
          return [
            {
              id: 'submit',
              label,
              run: async () => {
                const before = location.hash
                await submit(urls)
                // to the queue (or its error), unless it opened the song already done
                if (location.hash === before) go('#/')
              },
            },
          ]
        },
      },
      { id: 'app.library', group: 'General', label: 'Go to the library', keys: [], keywords: 'home', run: () => go('#/') },
      { id: 'app.system', group: 'General', label: 'Go to the system page', keys: [], keywords: 'health dependencies versions about', run: () => go('#/about') },
      {
        id: 'app.theme',
        group: 'General',
        label: 'Toggle the theme (light / dark)',
        keys: [],
        keywords: 'dark mode light mode appearance',
        run: () => setTheme(document.documentElement.classList.contains('dark') ? 'light' : 'dark'),
      },
      { id: 'app.themeSystem', group: 'General', label: 'Theme: follow the system', keys: [], keywords: 'dark light mode appearance auto', enabled: () => theme.pref !== 'system', run: () => setTheme('system') },
    ]),
  )
  // the songs to search in the palette, from any page
  $effect(() => {
    if (palette.open && !library.loaded) refreshLibrary()
  })

  onMount(() => {
    // once at start, for the warning dot (the System page re-checks)
    if (route.current.name !== 'about') refreshHealth()
    // keep the queue fresh and follow whichever job is running, on every page
    refreshQueue()
    const t = setInterval(() => refreshQueue().catch(() => {}), 3000)
    // the running commit, and whether master has moved on (the deploy watcher polls every 30 s)
    refreshVersion()
    const tv = setInterval(refreshVersion, 15000)
    return () => {
      clearInterval(t)
      clearInterval(tv)
    }
  })
</script>

<svelte:window onkeydown={handleShortcut} />
<Shortcuts bind:open={showShortcuts} />
<Palette />

<div class="mx-auto flex min-h-screen max-w-7xl flex-col px-4 pb-16 sm:px-6">
  <header class="flex h-16 items-center justify-between gap-2">
    <button class="flex items-center gap-2.5 rounded-lg" onclick={() => go('#/')}>
      <!-- mark: a strip of tab staff, the thing the app reads -->
      <svg viewBox="0 0 24 24" class="size-6" aria-hidden="true">
        <rect width="24" height="24" rx="6" class="fill-accent" />
        <path d="M5 7.5h14M5 10.5h14M5 13.5h14M5 16.5h14" stroke="#12110f" stroke-width="1.25" stroke-linecap="round" />
      </svg>
      <span class="text-base font-medium whitespace-nowrap">video <span class="text-fg-3">→</span> tab</span>
    </button>
    <nav class="flex items-center gap-2">
      {#if job.stage && job.stage !== 'done' && job.stage !== 'error' && route.current.name !== 'home'}
        <button class="btn-ghost" onclick={() => go('#/')}>
          <span class="size-1.5 rounded-full bg-accent"></span>
          <span class="hidden sm:inline">Processing</span>{#if waiting}<span class="font-mono text-fg-3 tabular-nums">+{waiting}<span class="hidden sm:inline"> queued</span></span>{/if}
        </button>
      {/if}
      <button class="btn-ghost max-sm:px-2.5" onclick={() => go('#/')} aria-label="Library"><Library size={16} class="text-fg-2" /> <span class="hidden sm:inline">Library</span></button>
      <button class="btn-ghost relative max-sm:px-2.5" onclick={() => go('#/about')} title="Dependencies and versions" aria-label="System">
        <Activity size={16} class="text-fg-2" /> <span class="hidden sm:inline">System</span>
        {#if system.health?.status === 'degraded'}
          <span class="absolute -top-0.5 -right-0.5 size-2 rounded-full bg-negative" title="Something required is missing"></span>
        {/if}
      </button>
      <button class="btn-ghost px-2.5" onclick={() => openPalette()} title={`Command palette${shortcutHint('app.palette')}`} aria-label="Command palette"><Command size={16} class="text-fg-2" /></button>
      <button class="btn-ghost px-2.5 pointer-coarse:hidden" onclick={() => (showShortcuts = true)} title={`Keyboard shortcuts${shortcutHint('app.shortcuts')}`} aria-label="Keyboard shortcuts"><Keyboard size={16} class="text-fg-2" /></button>
      <button class="btn-ghost px-2.5" onclick={cycleTheme} title={themeLabel} aria-label={themeLabel}>
        {#if theme.pref === 'light'}<Sun size={16} class="text-fg-2" />{:else if theme.pref === 'dark'}<Moon size={16} class="text-fg-2" />{:else}<Monitor size={16} class="text-fg-2" />{/if}
      </button>
    </nav>
  </header>

  <main class="flex-1">
    {#if route.current.name === 'song'}
      {#key route.current.id}
        <SongView id={route.current.id} tab={route.current.tab} page={route.current.page} />
      {/key}
    {:else if route.current.name === 'about'}
      <About />
    {:else}
      <Home />
    {/if}
  </main>

  <footer class="mt-12 flex justify-end">
    <VersionBadge />
  </footer>
</div>
