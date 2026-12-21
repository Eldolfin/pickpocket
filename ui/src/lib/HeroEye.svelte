<script lang="ts">
  // The landing page figure: the mark, large, across a tab staff. Fret numbers drift along
  // the strings into the eye: faint on the way in (the video), sharp on the way out (the
  // tab). The pupil follows the pointer, the eye blinks now and then and opens wide when a
  // valid link is pasted (`excited`). Animations are CSS transforms; the pointer moves one
  // element's style directly (no reactive state per frame). Still with reduced motion.
  import { onMount } from 'svelte'
  import { EYE, GLINT, PUPIL } from './brand'

  let { excited = false }: { excited?: boolean } = $props()
  const uid = $props.id()

  const W = 520
  const H = 200
  const CX = W / 2
  const CY = H / 2
  const S = 10 // eye scale, 32-unit grid -> figure
  const STRINGS = [0, 1, 2, 3, 4, 5].map((i) => CY + (i - 2.5) * 17)
  const toEye = (y: number) => 16 + (y - CY) / S

  // a bar or two of fingerpicking, repeated along the staff: [string, x, fret]
  const NOTES: [number, number, string][] = []
  const pattern = ['0', '2', '2', '1', '0', '3', '2', '0', '5', '7', '3', '1']
  for (let i = 0; i < 26; i++) {
    const s = [5, 2, 1, 0, 3, 1, 2, 4][i % 8]
    NOTES.push([s, 10 + i * 20, pattern[(i * 7) % pattern.length]])
  }

  let pupil: SVGGElement
  let svg: SVGSVGElement
  let blinking = $state(false)

  onMount(() => {
    if (matchMedia('(prefers-reduced-motion: reduce)').matches) return
    let frame = 0
    let px = 0
    let py = 0
    const look = () => {
      frame = 0
      const r = svg.getBoundingClientRect()
      const ex = r.left + r.width / 2
      const ey = r.top + r.height / 2
      const dx = px - ex
      const dy = py - ey
      const d = Math.hypot(dx, dy) || 1
      const reach = Math.min(1, d / 400)
      pupil.style.transform = `translate(${((dx / d) * 4 * reach).toFixed(2)}px, ${((dy / d) * 2.2 * reach).toFixed(2)}px)`
    }
    const onmove = (e: PointerEvent) => {
      px = e.clientX
      py = e.clientY
      if (!frame) frame = requestAnimationFrame(look)
    }
    window.addEventListener('pointermove', onmove, { passive: true })

    let timer: ReturnType<typeof setTimeout>
    const blink = () => {
      blinking = true
      setTimeout(() => (blinking = false), 260)
      timer = setTimeout(blink, 2500 + Math.random() * 5000)
    }
    timer = setTimeout(blink, 1800)
    return () => {
      window.removeEventListener('pointermove', onmove)
      cancelAnimationFrame(frame)
      clearTimeout(timer)
    }
  })
</script>

{#snippet notes(cls: string)}
  <g class="stream {cls}">
    {#each [0, W] as off}
      {#each NOTES as [s, x, fret]}
        <g transform="translate({x + off - W} {STRINGS[s]})">
          <rect x="-6" y="-7" width="12" height="14" class="fill-page" />
          <text text-anchor="middle" dominant-baseline="central" y="0.5">{fret}</text>
        </g>
      {/each}
    {/each}
  </g>
{/snippet}

<svg bind:this={svg} viewBox="0 0 {W} {H}" class={["hero-eye w-full", { excited }]} aria-hidden="true">
  <defs>
    <clipPath id="in-{uid}"><rect width={CX} height={H} /></clipPath>
    <clipPath id="out-{uid}"><rect x={CX} width={CX} height={H} /></clipPath>
    <clipPath id="eye-{uid}"><path d={EYE} /></clipPath>
    <linearGradient id="fade-{uid}">
      <stop offset="0" stop-color="white" stop-opacity="0" />
      <stop offset="0.18" stop-color="white" />
      <stop offset="0.82" stop-color="white" />
      <stop offset="1" stop-color="white" stop-opacity="0" />
    </linearGradient>
    <mask id="edges-{uid}"><rect width={W} height={H} fill="url(#fade-{uid})" /></mask>
  </defs>

  <g mask="url(#edges-{uid})">
    <g class="stroke-fg/20" stroke-width="1.25">
      {#each STRINGS as y}<path d="M0 {y}H{W}" />{/each}
    </g>
    <g clip-path="url(#in-{uid})">{@render notes('unread fill-fg-3')}</g>
    <g clip-path="url(#out-{uid})">{@render notes('read fill-fg')}</g>
  </g>

  <g transform="translate({CX - 16 * S} {CY - 16 * S}) scale({S})">
    <g class={["lid", { blinking }]}>
      <path d={EYE} class="fill-accent" />
      <g clip-path="url(#eye-{uid})" class="stroke-on-accent" stroke-opacity="0.3" stroke-width={1.5 / S}>
        {#each STRINGS as y}<path d="M0 {toEye(y)}h32" />{/each}
      </g>
      <g bind:this={pupil} class="look">
        <g class="iris">
          <circle {...PUPIL} class="fill-on-accent" />
          <circle {...GLINT} class="fill-accent" />
        </g>
      </g>
    </g>
  </g>
</svg>

<style>
  .hero-eye {
    font-family: var(--font-mono);
    font-size: 14px;
    font-weight: 500;
  }
  .stream {
    animation: drift 18s linear infinite;
  }
  .unread {
    opacity: 0.7;
    filter: blur(0.8px);
  }
  @keyframes drift {
    to {
      transform: translateX(520px);
    }
  }
  .lid,
  .iris {
    transform-box: fill-box;
    transform-origin: center;
  }
  .lid {
    transition: transform 0.12s ease-in;
  }
  .lid.blinking {
    transform: scaleY(0.06);
  }
  .look {
    transition: transform 0.25s var(--ease-out);
  }
  .iris {
    transition: transform 0.4s var(--ease-out);
  }
  .excited .iris {
    transform: scale(1.14);
  }
  @media (prefers-reduced-motion: reduce) {
    .stream {
      animation: none;
    }
  }
</style>
