<script lang="ts">
  import { Repeat, Snail, X } from 'lucide-svelte'
  import { embedUrl, type YouTubePlayer } from './player.svelte'
  import { clearLoop, setSpeed, speedLabel, SPEEDS } from './practice'

  let { id, player }: { id: string; player: YouTubePlayer } = $props()
</script>

<div class="overflow-hidden rounded-2xl border border-fg/8 bg-black">
  <iframe
    {@attach player.attach}
    title="Video"
    class="aspect-video w-full"
    src={embedUrl(id)}
    allow="autoplay; encrypted-media; picture-in-picture"
    allowfullscreen
  ></iframe>
</div>
<!-- practice controls: speed and the bar loop -->
<div class="mt-2 flex min-h-8 flex-wrap items-center gap-2 text-xs text-fg-3">
  <div class="inline-flex items-center gap-0.5 rounded-lg border border-fg/8 bg-surface p-0.5" role="group" aria-label="Playback speed">
    <Snail size={14} class="mx-1" aria-hidden="true" />
    {#each SPEEDS as s}
      <button
        class="h-6 rounded-md px-2 font-mono tabular-nums pointer-coarse:h-9 transition-colors duration-150 ease-out {player.rate === s ? 'bg-raised text-fg' : 'text-fg-3 hover:text-fg-2'}"
        aria-pressed={player.rate === s}
        title={`Play the video at ${speedLabel(s)} speed`}
        onclick={() => setSpeed(player, s)}>{speedLabel(s)}</button
      >
    {/each}
  </div>
  {#if player.loop}
    <span class="inline-flex h-7 items-center gap-1.5 rounded-lg border border-accent/40 bg-accent/10 pr-0.5 pl-2 text-accent pointer-coarse:h-10">
      <Repeat size={14} aria-hidden="true" />
      <span class="tabular-nums">Looping {player.loop.from === player.loop.to ? `bar ${player.loop.from}` : `bars ${player.loop.from}–${player.loop.to}`}</span>
      <button
        class="grid size-6 place-items-center rounded-md pointer-coarse:size-9 transition-colors duration-150 ease-out hover:bg-accent/15"
        onclick={() => clearLoop(player)}
        title="Stop looping"
        aria-label="Stop looping"><X size={14} /></button
      >
    </span>
  {/if}
</div>
