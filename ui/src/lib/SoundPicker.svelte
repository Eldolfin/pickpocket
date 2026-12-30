<script lang="ts">
  // The guitar sound of the synth: a button next to the playback controls opening a
  // popover with the presets and a few knobs (sound.svelte.ts).
  import { Guitar, RotateCcw, Volume2 } from 'lucide-svelte'
  import { KNOBS, PRESETS } from './guitar'
  import { sound } from './sound.svelte'

  let { compact = false }: { compact?: boolean } = $props()

  const id = `sound-${Math.random().toString(36).slice(2, 8)}`
  let button: HTMLButtonElement | undefined = $state()
  let pop: HTMLDivElement | undefined = $state()

  // the popover is in the top layer (not clipped by the panel): place it under the button
  // (on beforetoggle too, so it doesn't flash elsewhere first; its size is known after)
  function place(e: Event) {
    if ((e as ToggleEvent).newState !== 'open' || !button || !pop) return
    const r = button.getBoundingClientRect()
    const w = pop.offsetWidth || 288
    const h = pop.offsetHeight
    const left = Math.max(8, Math.min(r.left, innerWidth - w - 8))
    const below = r.bottom + 6
    const top = below + h > innerHeight - 8 && r.top - h - 6 > 8 ? r.top - h - 6 : below
    pop.style.left = `${left}px`
    pop.style.top = `${top}px`
  }
</script>

<button
  bind:this={button}
  popovertarget={id}
  class="inline-flex h-8 items-center gap-1.5 rounded-lg border border-fg/8 bg-raised px-2 text-xs text-fg-2 transition-colors duration-150 ease-out hover:bg-raised-hover hover:text-fg"
  title="Guitar sound"
  aria-label="Guitar sound"
>
  <Guitar size={14} />
  {#if !compact}<span class="max-w-28 truncate">{sound.preset.name}{sound.modified ? ' *' : ''}</span>{/if}
</button>

<div
  bind:this={pop}
  {id}
  popover="auto"
  onbeforetoggle={place}
  ontoggle={place}
  class="panel fixed inset-auto m-0 w-72 p-3 text-sm text-fg shadow-2xl"
>
  <div class="mb-2 flex items-center justify-between">
    <span class="text-xs font-medium text-fg-3">Guitar sound</span>
    <button
      class="inline-flex h-7 items-center gap-1.5 rounded-md bg-accent px-2 text-xs text-on-accent transition-colors duration-150 ease-out hover:bg-accent-hover"
      onclick={() => sound.preview()}
      title="Strum a chord with this sound"
    >
      <Volume2 size={14} /> Hear it
    </button>
  </div>
  <div class="grid grid-cols-2 gap-1" role="radiogroup" aria-label="Preset">
    {#each PRESETS as p (p.id)}
      <button
        role="radio"
        aria-checked={sound.preset.id === p.id}
        class="rounded-md border px-2 py-1.5 text-left text-xs transition-colors duration-150 ease-out {sound.preset.id === p.id
          ? 'border-accent/50 bg-accent/10 text-fg'
          : 'border-fg/8 bg-raised text-fg-2 hover:bg-raised-hover hover:text-fg'}"
        onclick={() => sound.select(p.id)}
        title={p.hint}
      >
        {p.name}
      </button>
    {/each}
  </div>
  <div class="mt-3 flex flex-col gap-2">
    {#each KNOBS as k (k.key)}
      <label class="flex items-center gap-2 text-xs text-fg-3" title={k.hint}>
        <span class="w-16 shrink-0">{k.label}</span>
        <input
          type="range"
          min="0"
          max="1"
          step="0.01"
          value={sound.knobs[k.key]}
          oninput={(e) => sound.set(k.key, Number(e.currentTarget.value))}
          class="min-w-0 flex-1 accent-accent"
        />
      </label>
    {/each}
  </div>
  <div class="mt-2 flex items-end justify-between gap-2 text-xs text-fg-3">
    <span class="min-w-0">{sound.preset.hint}</span>
    <button
      class="inline-flex shrink-0 items-center gap-1 rounded-md px-1.5 py-1 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg disabled:pointer-events-none disabled:opacity-40"
      onclick={() => sound.reset()}
      disabled={!sound.modified}
      title="Back to the preset's settings"
    >
      <RotateCcw size={12} /> Reset
    </button>
  </div>
</div>
