<script lang="ts">
  // The mark (an eye across the strings, see brand.ts). It blinks when hovered and, while
  // a job runs, its pupil scans left and right like it's reading a line of tab. CSS only.
  import { EYE, EYE_STRINGS, GLINT, PUPIL } from './brand'

  let { class: cls = 'h-5 w-auto', reading = false }: { class?: string; reading?: boolean } = $props()
  const uid = $props.id()
</script>

<svg viewBox="0 6.5 32 19" class={["logo", cls, { reading }]} aria-hidden="true">
  <defs><clipPath id="eye-{uid}"><path d={EYE} /></clipPath></defs>
  <g class="lid">
    <path d={EYE} class="fill-accent" />
    <g clip-path="url(#eye-{uid})" class="stroke-on-accent" stroke-width="1.3">
      {#each EYE_STRINGS as y}<path d="M0 {y}h32" />{/each}
    </g>
    <g class="pupil">
      <circle {...PUPIL} class="fill-on-accent" />
      <circle {...GLINT} class="fill-accent" />
    </g>
  </g>
</svg>

<style>
  .lid,
  .pupil {
    transform-box: fill-box;
    transform-origin: center;
  }
  :global(button:hover) > .logo .lid,
  .logo:hover .lid {
    animation: blink 0.32s var(--ease-out);
  }
  .reading .pupil {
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
      transform: translateX(-3.2px);
    }
    70% {
      transform: translateX(3.2px);
    }
    85% {
      transform: translateX(3.2px) translateY(0.6px);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .lid,
    .pupil {
      animation: none !important;
    }
  }
</style>
