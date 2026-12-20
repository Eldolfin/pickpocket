<script lang="ts">
  // A YouTube channel's avatar, or its initial when there's no (loadable) image.
  let { src, name, size = 20 }: { src: string; name: string; size?: number } = $props()
  let failed = $state(false)
  $effect(() => {
    src
    failed = false
  })
  const initial = $derived((name.trim()[0] ?? '?').toUpperCase())
</script>

{#if src && !failed}
  <img {src} alt="" referrerpolicy="no-referrer" loading="lazy" class="shrink-0 rounded-full object-cover ring-1 ring-white/10" style="width: {size}px; height: {size}px" onerror={() => (failed = true)} />
{:else}
  <span
    class="grid shrink-0 place-items-center rounded-full bg-stone-700 font-medium text-stone-200 ring-1 ring-white/10"
    style="width: {size}px; height: {size}px; font-size: {Math.round(size * 0.5)}px"
    aria-hidden="true">{initial}</span
  >
{/if}
