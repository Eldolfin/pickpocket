<script lang="ts">
  // A short engraved tab excerpt (6/8 arpeggio over Em), drawn in code: what the app produces.
  const strings = [1, 2, 3, 4, 5, 6]
  const y = (s: number) => 28 + (s - 1) * 10
  const pattern = [6, 3, 2, 1, 2, 3]
  const bars = [24, 164]
  const notes = bars.flatMap((x0) => pattern.map((s, i) => ({ x: x0 + 20 + i * 20, s, fret: 0 })))
  const beams = bars.flatMap((x0) => [0, 3].map((i) => ({ x1: x0 + 20 + i * 20, x2: x0 + 20 + (i + 2) * 20 })))
</script>

<svg viewBox="0 0 320 112" class="w-full" role="img" aria-label="Example of an engraved tab: two bars over Em">
  <g fill="#1f1b16">
    <text x="44" y="14" font-size="10" font-weight="500">Em</text>
    <text x="4" y="45" font-size="8" font-weight="600" letter-spacing="0.5">T</text>
    <text x="4" y="56" font-size="8" font-weight="600" letter-spacing="0.5">A</text>
    <text x="4" y="67" font-size="8" font-weight="600" letter-spacing="0.5">B</text>
  </g>
  <g stroke="#1f1b16" stroke-width="0.75">
    {#each strings as s}<line x1="18" x2="304" y1={y(s)} y2={y(s)} opacity="0.5" />{/each}
    {#each [18, 164, 304] as x}<line x1={x} x2={x} y1={y(1)} y2={y(6)} />{/each}
    {#each notes as n}<line x1={n.x} x2={n.x} y1={y(6) + 8} y2="102" />{/each}
  </g>
  {#each beams as b}<rect x={b.x1 - 0.375} y="100" width={b.x2 - b.x1 + 0.75} height="2.5" fill="#1f1b16" />{/each}
  <g font-family="ui-monospace, 'SF Mono', Menlo, monospace" font-size="10" text-anchor="middle" fill="#1f1b16">
    {#each notes as n}
      <rect x={n.x - 4} y={y(n.s) - 6} width="8" height="12" fill="#fdfbf7" />
      <text x={n.x} y={y(n.s) + 3.5}>{n.fret}</text>
    {/each}
  </g>
</svg>
