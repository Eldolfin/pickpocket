<script lang="ts">
  import { Eye, Image, Pencil, Play } from 'lucide-svelte'
  import { file, fmtTime, type SongDetail } from './api'
  import { go } from './state.svelte'
  import type { YouTubePlayer } from './player.svelte'
  import VideoPlayer from './VideoPlayer.svelte'

  let { song, player }: { song: SongDetail; player: YouTubePlayer } = $props()
  let showRead = $state(false)
  let clicked = $state<number | null>(null)
  // the page being played (or the last one clicked, until the player reports its time)
  const active = $derived(song.page_list.find((p) => p.start <= player.time && player.time < p.end)?.index ?? clicked)

  function seek(t: number, index: number) {
    clicked = index
    player.seek(t)
  }

  // open the editor on this page's bars, with the strip pinned above the text
  const edit = (index: number) => go(`#/song/${song.id}/edit/${index}`)
  const barRange = (bars?: number[]) =>
    !bars?.length ? null : bars.length === 1 ? `bar ${bars[0]}` : `bars ${bars[0]}–${bars[bars.length - 1]}`
</script>

<div class="grid gap-5 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
  <div class="lg:sticky lg:top-5 lg:self-start">
    <VideoPlayer id={song.id} {player} />
    <p class="mt-3 text-sm text-stone-500">Click a page to play the video from there and compare with the tab. In “What was read”, click a page to fix its bars in the editor.</p>
    <div class="mt-3 inline-flex rounded-xl border border-white/10 bg-white/5 p-1 text-sm">
      <button class="inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 transition {!showRead ? 'bg-white/10 text-stone-100' : 'text-stone-500'}" onclick={() => (showRead = false)}><Image size={14} /> Video frame</button>
      <button class="inline-flex items-center gap-1.5 rounded-lg px-3 py-1.5 transition {showRead ? 'bg-white/10 text-stone-100' : 'text-stone-500'}" onclick={() => (showRead = true)}><Eye size={14} /> What was read</button>
    </div>
  </div>

  <div class="space-y-3">
    {#each song.page_list as p, i (p.index)}
      {#if p.label && p.label !== song.page_list[i - 1]?.label}
        <h3 class="pt-3 text-sm font-semibold tracking-wide text-amber-300 uppercase">{p.label}</h3>
      {/if}
      <div class="overflow-hidden rounded-xl border transition {active === p.index ? 'border-amber-400/60 ring-2 ring-amber-400/20' : 'border-white/10 hover:border-white/25'}">
        <div class="flex items-center gap-3 bg-stone-900/80 px-3 py-1.5 text-xs text-stone-400">
          <span>Page {p.index + 1}</span>
          <button class="inline-flex items-center gap-1 hover:text-amber-300" onclick={() => edit(p.index)} title="Edit the bars of this page">
            <Pencil size={12} /> {barRange(p.bars) ?? 'Edit'}
          </button>
          <button class="ml-auto inline-flex items-center gap-1 hover:text-amber-300" onclick={() => seek(p.start, p.index)} title="Play the video from this page">
            <Play size={12} /> {fmtTime(p.start)} – {fmtTime(p.end)}
          </button>
        </div>
        <button
          class="block w-full"
          onclick={() => (showRead ? edit(p.index) : seek(p.start, p.index))}
          title={showRead ? 'Edit the bars of this page' : 'Play the video from this page'}
        >
          <img src={file(song.id, showRead ? p.ocr : p.image)} alt={`page ${p.index + 1}`} class="w-full bg-white" loading="lazy" />
        </button>
      </div>
    {/each}
  </div>
</div>
