<script lang="ts">
  import { Eye, Image, Pencil, Play } from 'lucide-svelte'
  import { file, fmtTime, type SongDetail } from './api'
  import { go } from './state.svelte'
  import { atVideo, type YouTubePlayer } from './player.svelte'
  import VideoPlayer from './VideoPlayer.svelte'

  let { song, player }: { song: SongDetail; player: YouTubePlayer } = $props()
  let showRead = $state(false)
  let clicked = $state<number | null>(null)
  // the page being played (or the last one clicked, until the player reports its time)
  const playingPage = atVideo(() => player, (t) => song.page_list.find((p) => p.start <= t && t < p.end)?.index)
  const active = $derived(playingPage.current ?? clicked)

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
    <p class="mt-3 text-sm text-fg-3">Click or tap a page to play the video from there and compare it with the tab. In “What was read”, click a page to fix its bars in the editor</p>
    <div class="mt-4 flex rounded-xl border sm:inline-flex border-fg/8 bg-surface p-1 text-sm">
      <button class="inline-flex h-8 flex-1 items-center justify-center gap-2 rounded-lg px-3 transition-colors duration-150 ease-out pointer-coarse:h-10 sm:flex-none {!showRead ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}" aria-pressed={!showRead} onclick={() => (showRead = false)}><Image size={16} /> Video frame</button>
      <button class="inline-flex h-8 flex-1 items-center justify-center gap-2 rounded-lg px-3 transition-colors duration-150 ease-out pointer-coarse:h-10 sm:flex-none {showRead ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}" aria-pressed={showRead} onclick={() => (showRead = true)}><Eye size={16} /> What was read</button>
    </div>
    {#if showRead}
      <p class="mt-2 text-xs leading-5 text-fg-3">Under each strip: <span class="text-blue-400">notes read</span>, <span class="text-orange-400 underline">uncertain ones</span> underlined (check them first).</p>
    {/if}
  </div>

  <div class="space-y-3">
    {#each song.page_list as p, i (p.index)}
      {#if p.label && p.label !== song.page_list[i - 1]?.label}
        <h3 class="pt-4 text-sm font-medium text-fg">{p.label}</h3>
      {/if}
      <div class="overflow-hidden rounded-xl border transition-colors duration-150 ease-out {active === p.index ? 'border-accent/70 transition-none' : 'border-fg/8 hover:border-fg/20'}">
        <div class="flex items-center gap-3 bg-surface px-3 py-1.5 text-xs text-fg-3">
          <span>Page {p.index + 1}</span>
          <button class="inline-flex items-center gap-1.5 font-mono tabular-nums transition-colors duration-150 ease-out hover:text-fg" onclick={() => edit(p.index)} title="Edit the bars of this page">
            <Pencil size={12} /> {barRange(p.bars) ?? 'Edit'}
          </button>
          <button class="ml-auto inline-flex items-center gap-1.5 font-mono tabular-nums transition-colors duration-150 ease-out hover:text-fg {active === p.index ? 'text-accent' : ''}" onclick={() => seek(p.start, p.index)} title="Play the video from this page">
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
