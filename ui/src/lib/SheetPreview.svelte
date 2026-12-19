<script lang="ts">
  import { FileText } from 'lucide-svelte'
  import { file } from './api'

  let { song, pages, version, compact = false }: { song: string; pages: string[]; version: number; compact?: boolean } = $props()
</script>

{#if pages.length === 0}
  <div class="glass grid place-items-center gap-2 py-20 text-stone-500"><FileText size={26} /> No sheet yet.</div>
{:else}
  <div class="space-y-6 {compact ? '' : 'mx-auto max-w-4xl'}">
    {#each pages as p, i (p)}
      <div class="relative">
        <img
          src={file(song, p, version)}
          alt={`Sheet page ${i + 1}`}
          class="w-full rounded-md bg-white shadow-2xl shadow-black/60 ring-1 ring-black/5"
        />
        <span class="absolute right-3 bottom-2 text-[10px] text-stone-400">{i + 1} / {pages.length}</span>
      </div>
    {/each}
  </div>
{/if}
