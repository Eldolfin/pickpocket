<script lang="ts">
  import { Library } from 'lucide-svelte'
  import Home from './lib/Home.svelte'
  import SongView from './lib/SongView.svelte'
  import { onMount } from 'svelte'
  import { go, job, queue, refreshQueue, route } from './lib/state.svelte'

  const waiting = $derived(queue.jobs.filter((j) => j.status === 'queued').length)

  // keep the queue fresh and follow whichever job is running, on every page
  onMount(() => {
    refreshQueue()
    const t = setInterval(() => refreshQueue().catch(() => {}), 3000)
    return () => clearInterval(t)
  })
</script>

<div class="mx-auto flex min-h-screen max-w-7xl flex-col px-6 pb-16">
  <header class="flex h-16 items-center justify-between">
    <button class="flex items-center gap-2.5 rounded-lg" onclick={() => go('#/')}>
      <!-- mark: a strip of tab staff, the thing the app reads -->
      <svg viewBox="0 0 24 24" class="size-6" aria-hidden="true">
        <rect width="24" height="24" rx="6" class="fill-accent" />
        <path d="M5 7.5h14M5 10.5h14M5 13.5h14M5 16.5h14" stroke="#12110f" stroke-width="1.25" stroke-linecap="round" />
      </svg>
      <span class="text-base font-medium">video <span class="text-fg-3">→</span> tab</span>
    </button>
    <nav class="flex items-center gap-2">
      {#if job.stage && job.stage !== 'done' && job.stage !== 'error' && route.current.name !== 'home'}
        <button class="btn-ghost" onclick={() => go('#/')}>
          <span class="size-1.5 rounded-full bg-accent"></span>
          Processing{#if waiting}<span class="font-mono text-fg-3 tabular-nums">+{waiting} queued</span>{/if}
        </button>
      {/if}
      <button class="btn-ghost" onclick={() => go('#/')}><Library size={16} class="text-fg-2" /> Library</button>
    </nav>
  </header>

  <main class="flex-1">
    {#if route.current.name === 'song'}
      {#key route.current.id}
        <SongView id={route.current.id} tab={route.current.tab} page={route.current.page} />
      {/key}
    {:else}
      <Home />
    {/if}
  </main>
</div>
