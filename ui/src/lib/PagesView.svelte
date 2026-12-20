<script lang="ts">
  import { Eye, Image, Play } from 'lucide-svelte'
  import { file, fmtTime, type SongDetail } from './api'

  let { song }: { song: SongDetail } = $props()
  let showRead = $state(false)
  let active = $state<number | null>(null)
  let player: HTMLIFrameElement | undefined = $state()

  // YouTube iframe API via postMessage (no script needed)
  function seek(t: number, index: number) {
    active = index
    const cmd = (func: string, args: unknown[] = []) =>
      player?.contentWindow?.postMessage(JSON.stringify({ event: 'command', func, args }), '*')
    cmd('seekTo', [t, true])
    cmd('playVideo')
  }
</script>

<div class="grid gap-5 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)]">
  <div class="lg:sticky lg:top-5 lg:self-start">
    <div class="overflow-hidden rounded-2xl border border-fg/8 bg-black">
      <iframe
        bind:this={player}
        title="Video"
        class="aspect-video w-full"
        src={`https://www.youtube-nocookie.com/embed/${song.id}?enablejsapi=1&rel=0&modestbranding=1`}
        allow="autoplay; encrypted-media; picture-in-picture"
        allowfullscreen
      ></iframe>
    </div>
    <p class="mt-3 text-sm text-fg-3">Click a page to play the video from there and compare it with the tab</p>
    <div class="mt-4 inline-flex rounded-xl border border-fg/8 bg-surface p-1 text-sm">
      <button class="inline-flex h-8 items-center gap-2 rounded-lg px-3 transition-colors duration-150 ease-out {!showRead ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}" aria-pressed={!showRead} onclick={() => (showRead = false)}><Image size={16} /> Video frame</button>
      <button class="inline-flex h-8 items-center gap-2 rounded-lg px-3 transition-colors duration-150 ease-out {showRead ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}" aria-pressed={showRead} onclick={() => (showRead = true)}><Eye size={16} /> What was read</button>
    </div>
  </div>

  <div class="space-y-3">
    {#each song.page_list as p, i (p.index)}
      {#if p.label && p.label !== song.page_list[i - 1]?.label}
        <h3 class="pt-4 text-sm font-medium text-fg">{p.label}</h3>
      {/if}
      <button
        class="group block w-full overflow-hidden rounded-xl border text-left transition-colors duration-150 ease-out {active === p.index ? 'border-accent/70' : 'border-fg/8 hover:border-fg/20'}"
        onclick={() => seek(p.start, p.index)}
      >
        <div class="flex items-center justify-between bg-surface px-3 py-1.5 text-xs text-fg-3">
          <span>Page {p.index + 1}</span>
          <span class="inline-flex items-center gap-1.5 font-mono tabular-nums transition-colors duration-150 ease-out group-hover:text-fg {active === p.index ? 'text-accent' : ''}"><Play size={12} /> {fmtTime(p.start)} – {fmtTime(p.end)}</span>
        </div>
        <img src={file(song.id, showRead ? p.ocr : p.image)} alt={`page ${p.index + 1}`} class="w-full bg-white" loading="lazy" />
      </button>
    {/each}
  </div>
</div>
