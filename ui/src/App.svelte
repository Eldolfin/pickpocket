<script lang="ts">
  import { Guitar, Library } from 'lucide-svelte'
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

<div class="mx-auto flex min-h-screen max-w-7xl flex-col px-5 pb-16">
  <header class="flex items-center justify-between py-5">
    <button class="group flex items-center gap-2.5" onclick={() => go('#/')}>
      <span class="grid size-9 place-items-center rounded-xl bg-gradient-to-br from-amber-400 to-rose-500 text-stone-950 shadow-lg shadow-rose-500/20 transition group-hover:rotate-[-6deg]">
        <Guitar size={20} strokeWidth={2.2} />
      </span>
      <span class="text-lg font-semibold tracking-tight">video <span class="text-stone-500">→</span> <span class="gradient-text">tab</span></span>
    </button>
    <nav class="flex items-center gap-2">
      {#if job.stage && job.stage !== 'done' && job.stage !== 'error' && route.current.name !== 'home'}
        <button class="btn-ghost" onclick={() => go('#/')}>
          <span class="relative flex size-2"><span class="absolute inline-flex size-full animate-ping rounded-full bg-amber-400 opacity-75"></span><span class="relative inline-flex size-2 rounded-full bg-amber-400"></span></span>
          Processing…{#if waiting}<span class="text-stone-500">+{waiting} queued</span>{/if}
        </button>
      {/if}
      <button class="btn-ghost" onclick={() => go('#/')}><Library size={16} /> Library</button>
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
