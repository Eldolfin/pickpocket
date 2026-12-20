<script lang="ts">
  import { Activity, Keyboard, Library, Monitor, Moon, Sun } from 'lucide-svelte'
  import { onMount } from 'svelte'
  import About from './lib/About.svelte'
  import { handleShortcut, registerActions, shortcutHint } from './lib/actions.svelte'
  import Home from './lib/Home.svelte'
  import Shortcuts from './lib/Shortcuts.svelte'
  import SongView from './lib/SongView.svelte'
  import { go, job, queue, refreshHealth, refreshQueue, route, system } from './lib/state.svelte'
  import { cycleTheme, theme } from './lib/theme.svelte'

  const themeLabel = $derived({ system: 'Theme: system', light: 'Theme: light', dark: 'Theme: dark' }[theme.pref])
  const waiting = $derived(queue.jobs.filter((j) => j.status === 'queued').length)

  let showShortcuts = $state(false)
  $effect(() =>
    registerActions([
      { id: 'app.shortcuts', group: 'General', label: 'Show the keyboard shortcuts', keys: ['?'], run: () => (showShortcuts = !showShortcuts) },
    ]),
  )

  onMount(() => {
    // once at start, for the warning dot (the System page re-checks)
    if (route.current.name !== 'about') refreshHealth()
    // keep the queue fresh and follow whichever job is running, on every page
    refreshQueue()
    const t = setInterval(() => refreshQueue().catch(() => {}), 3000)
    return () => clearInterval(t)
  })
</script>

<svelte:window onkeydown={handleShortcut} />
<Shortcuts bind:open={showShortcuts} />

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
</div>
