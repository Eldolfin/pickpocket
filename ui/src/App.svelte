<script lang="ts">
  import { Guitar, Library, Monitor, Moon, Sun } from 'lucide-svelte'
  import Home from './lib/Home.svelte'
  import SongView from './lib/SongView.svelte'
  import { go, job, route } from './lib/state.svelte'
  import { cycleTheme, theme } from './lib/theme.svelte'

  const themeLabel = $derived({ system: 'Theme: system', light: 'Theme: light', dark: 'Theme: dark' }[theme.pref])
</script>

<div class="mx-auto flex min-h-screen max-w-7xl flex-col px-3 pb-16 sm:px-5">
  <header class="flex items-center justify-between gap-2 py-3 sm:py-5">
    <button class="group flex items-center gap-2.5" onclick={() => go('#/')}>
      <span class="grid size-9 place-items-center rounded-xl bg-gradient-to-br from-amber-400 to-rose-500 text-stone-950 shadow-lg shadow-rose-500/20 transition group-hover:rotate-[-6deg]">
        <Guitar size={20} strokeWidth={2.2} />
      </span>
      <span class="text-lg font-semibold tracking-tight whitespace-nowrap">video <span class="text-stone-500">→</span> <span class="gradient-text">tab</span></span>
    </button>
    <nav class="flex items-center gap-2">
      {#if job.stage && job.stage !== 'done' && job.stage !== 'error' && route.current.name !== 'home'}
        <button class="btn-ghost" onclick={() => go('#/')}>
          <span class="relative flex size-2"><span class="absolute inline-flex size-full animate-ping rounded-full bg-amber-400 opacity-75"></span><span class="relative inline-flex size-2 rounded-full bg-amber-400"></span></span>
          <span class="hidden sm:inline">Processing…</span>
        </button>
      {/if}
      <button class="btn-ghost" onclick={() => go('#/')} aria-label="Library"><Library size={16} /> <span class="hidden sm:inline">Library</span></button>
      <button class="btn-ghost px-2.5" onclick={cycleTheme} title={themeLabel} aria-label={themeLabel}>
        {#if theme.pref === 'light'}<Sun size={16} />{:else if theme.pref === 'dark'}<Moon size={16} />{:else}<Monitor size={16} />{/if}
      </button>
    </nav>
  </header>

  <main class="flex-1">
    {#if route.current.name === 'song'}
      {#key route.current.id}
        <SongView id={route.current.id} tab={route.current.tab} />
      {/key}
    {:else}
      <Home />
    {/if}
  </main>
</div>
