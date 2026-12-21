<script lang="ts">
  // The mark in the header (shapes in LogoMark.svelte). It blinks when hovered and, while
  // a job runs, it looks left and right like it's reading a line of tab. CSS only.
  import LogoMark from './LogoMark.svelte'

  let { class: cls = 'h-6 w-auto', reading = false }: { class?: string; reading?: boolean } = $props()
</script>

<svg viewBox="2.4 9 27.2 15.6" class={['logo', cls, { reading }]} aria-hidden="true">
  <LogoMark />
</svg>

<style>
  .logo :global(.lid),
  .logo :global(.iris) {
    transform-box: fill-box;
    transform-origin: center;
  }
  :global(button:hover) > .logo :global(.lid),
  .logo:hover :global(.lid) {
    animation: blink 0.32s var(--ease-out);
  }
  .reading :global(.look) {
    animation: read 1.6s ease-in-out infinite;
  }
  @keyframes blink {
    45% {
      transform: scaleY(0.08);
    }
  }
  @keyframes read {
    0%,
    100% {
      transform: translateX(-2.6px);
    }
    70% {
      transform: translateX(2.6px);
    }
    85% {
      transform: translateX(2.6px) translateY(0.5px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .logo :global(.lid),
    .logo :global(.look) {
      animation: none !important;
    }
  }
</style>
