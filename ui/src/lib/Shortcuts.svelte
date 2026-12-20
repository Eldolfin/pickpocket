<script lang="ts">
  import { X } from 'lucide-svelte'
  import { actions, keyLabel } from './actions.svelte'

  // The keyboard shortcuts of the actions registered right now, by group.
  let { open = $bindable(false) }: { open?: boolean } = $props()

  let dialog: HTMLDialogElement | undefined = $state()
  $effect(() => {
    if (!dialog) return
    if (open && !dialog.open) dialog.showModal()
    else if (!open && dialog.open) dialog.close()
  })

  const groups = $derived.by(() => {
    const out = new Map<string, typeof actions.all>()
    for (const a of actions.all) if (a.keys.length) out.set(a.group, [...(out.get(a.group) ?? []), a])
    return [...out]
  })
</script>

<dialog
  bind:this={dialog}
  onclose={() => (open = false)}
  onclick={(e) => e.target === dialog && dialog.close()}
  aria-labelledby="shortcuts-title"
  class="panel m-auto w-[min(28rem,calc(100vw-2rem))] p-0 text-fg shadow-2xl backdrop:bg-black/50"
>
  <div class="flex h-12 items-center justify-between border-b border-fg/8 pr-2 pl-5">
    <h2 id="shortcuts-title" class="text-sm font-medium">Keyboard shortcuts</h2>
    <button class="grid size-8 place-items-center rounded-md text-fg-3 transition-colors duration-150 ease-out hover:bg-raised hover:text-fg" onclick={() => dialog?.close()} aria-label="Close"><X size={16} /></button>
  </div>
  <div class="max-h-[70vh] space-y-5 overflow-y-auto px-5 py-4">
    {#each groups as [group, list]}
      <section>
        <h3 class="mb-2 text-xs text-fg-3">{group}</h3>
        <dl class="space-y-1.5 text-sm">
          {#each list as a (a.id)}
            <div class="flex items-center justify-between gap-4">
              <dt class="text-fg-2">{a.label}</dt>
              <dd class="flex shrink-0 items-center gap-1">
                {#each a.keys as k, i}
                  {#if i}<span class="text-xs text-fg-3">or</span>{/if}
                  <kbd class="kbd">{keyLabel(k)}</kbd>
                {/each}
              </dd>
            </div>
          {/each}
        </dl>
      </section>
    {/each}
    <p class="text-xs leading-5 text-fg-3">Bluetooth page turners work too: they send the arrow or page keys</p>
  </div>
</dialog>
