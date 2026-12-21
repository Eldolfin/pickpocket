// User-facing branding (#79), kept in one place. index.html's <title> and the web app
// manifest get the name from here too (see vite.config.ts). The binary, crates, repo and
// API keep the `video-to-tab` name.

export const APP_NAME = 'Pickpocket'
/** One plain line saying what it is (manifest description, eyebrow on the landing page). */
export const TAGLINE = 'YouTube guitar lesson to tab sheet'

// The mark: a clay-style eye across two guitar strings, reading the frets. Values tuned by
// the user on a 32×32 grid (see LogoMark.svelte). The favicon (ui/public/favicon.svg) is a
// flat version of it; logo.svg, icon.svg and the PNG icons are the full one.

const almond = (w: number, h: number, c: number) =>
  `M${16 - w} 16C${16 - w + c} ${16 - h} ${16 + w - c} ${16 - h} ${16 + w} 16C${16 + w - c} ${16 + h} ${16 - w + c} ${16 + h} ${16 - w} 16Z`

export const MARK = {
  eye: almond(12.3, 7.8, 4.1),
  eyeball: almond(9.72, 6.14, 3.24),
  lid: { hi: '#fdf4e3', base: '#f2b544', lo: '#9b742c', light: { cx: 0.52, cy: 0.33 }, rim: '#61481b' },
  ball: { hi: '#fffbf5', base: '#fff6e6', edge: '#e9c9a3' },
  corner: { cx: 6.98, r: 1, color: '#ff6b5b' },
  iris: { r: 3.45, rim: '#0b3b38', deep: '#0f6f68', base: '#2fb7a8', glow: '#74cfc5' },
  pupil: { r: 2, color: '#14110d' },
  strings: { ys: [12.1, 19.9], x0: 3.2, x1: 28.8, width: 0.95, color: '#9aa3a8' },
  glint: { dx: -2, dy: -2.4, rx: 0.85, ry: 0.49, opacity: 0.92 },
  glint2: { dx: 2.2, dy: 2.16, r: 0.6, opacity: 0.5 },
  shadow: { dy: 1.6, blur: 1.4, color: '#3a1f00', opacity: 0.43 },
}
