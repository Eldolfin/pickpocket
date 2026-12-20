<script lang="ts">
  import { FileText } from 'lucide-svelte'
  import { file } from './api'

  let { song, pages, version, compact = false }: { song: string; pages: string[]; version: number; compact?: boolean } = $props()
</script>

{#if pages.length === 0}
  <div class="panel grid place-items-center gap-3 py-20 text-sm text-fg-3"><FileText size={24} /> No sheet yet</div>
{:else}
  <div class="space-y-6 {compact ? '' : 'mx-auto max-w-4xl'}">
    {#each pages as p, i (p)}
      <div class="relative">
        <img
          src={file(song, p, version)}
          alt={`Sheet page ${i + 1}`}
          class="w-full rounded-md bg-white shadow-[0_8px_24px_rgb(0_0_0/0.35)]"
        />
        <span class="absolute right-3 bottom-2 font-mono text-xs text-[#7b7266] tabular-nums">{i + 1} / {pages.length}</span>
      </div>
    {/each}
  </div>
{/if}
