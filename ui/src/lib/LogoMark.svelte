<svelte:options namespace="svg" />

<script lang="ts">
  // The mark's shapes on its 32×32 grid (values in brand.ts), to put inside an <svg>.
  // Parents animate it through classes: `.lid` (everything, for blinks), `.look` (iris,
  // pupil and glints, moved together to look around) and `.iris` (to dilate).
  import { MARK as M } from './brand'

  let { blinking = false }: { blinking?: boolean } = $props()
  const id = $props.id()
</script>

<defs>
  <radialGradient id="{id}-lid" cx={M.lid.light.cx} cy={M.lid.light.cy} r="0.95">
    <stop offset="0" stop-color={M.lid.hi} /><stop offset="0.5" stop-color={M.lid.base} /><stop offset="1" stop-color={M.lid.lo} />
  </radialGradient>
  <radialGradient id="{id}-ball" cx="0.42" cy="0.35" r="0.7">
    <stop offset="0" stop-color={M.ball.hi} /><stop offset="0.7" stop-color={M.ball.base} /><stop offset="1" stop-color={M.ball.edge} />
  </radialGradient>
  <radialGradient id="{id}-iris" cx="0.5" cy="0.5" r="0.5">
    <stop offset="0.52" stop-color={M.iris.rim} /><stop offset="0.66" stop-color={M.iris.deep} /><stop offset="0.8" stop-color={M.iris.base} />
    <stop offset="0.954" stop-color={M.iris.glow} /><stop offset="1" stop-color={M.iris.rim} />
  </radialGradient>
  <filter id="{id}-shadow" x="-30%" y="-60%" width="160%" height="240%">
    <feDropShadow dx="0" dy={M.shadow.dy} stdDeviation={M.shadow.blur} flood-color={M.shadow.color} flood-opacity={M.shadow.opacity} />
  </filter>
  <filter id="{id}-soft"><feGaussianBlur stdDeviation="0.5" /></filter>
  <clipPath id="{id}-eye"><path d={M.eye} /></clipPath>
</defs>
<g class={['lid', { blinking }]}>
  <path d={M.eye} fill="url(#{id}-lid)" filter="url(#{id}-shadow)" />
  <path d={M.eyeball} fill="url(#{id}-ball)" />
  <g clip-path="url(#{id}-eye)">
    <path d={M.eyeball} fill="none" stroke={M.lid.rim} stroke-opacity="0.45" stroke-width="1" filter="url(#{id}-soft)" transform="translate(0 -0.4)" />
  </g>
  <circle cx={M.corner.cx} cy="16" r={M.corner.r} fill={M.corner.color} />
  <g class="look">
    <g class="iris">
      <circle cx="16" cy="16" r={M.iris.r} fill="url(#{id}-iris)" />
      <circle cx="16" cy="16" r={M.pupil.r} fill={M.pupil.color} />
    </g>
  </g>
  <g fill="none" stroke-linecap="round">
    {#each M.strings.ys as y}
      <path d="M{M.strings.x0} {y}H{M.strings.x1}" stroke="#fff" stroke-opacity="0.5" stroke-width={M.strings.width * 0.6} transform="translate(0 {M.strings.width * 0.55})" />
      <path d="M{M.strings.x0} {y}H{M.strings.x1}" stroke={M.strings.color} stroke-width={M.strings.width} />
    {/each}
  </g>
  <g class="look">
    <ellipse cx={16 + M.glint.dx} cy={16 + M.glint.dy} rx={M.glint.rx} ry={M.glint.ry} fill="#fff" opacity={M.glint.opacity} transform="rotate(-25 {16 + M.glint.dx} {16 + M.glint.dy})" />
    <circle cx={16 + M.glint2.dx} cy={16 + M.glint2.dy} r={M.glint2.r} fill="#fff" opacity={M.glint2.opacity} />
  </g>
</g>
