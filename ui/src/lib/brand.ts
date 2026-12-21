// User-facing branding (#79), kept in one place. index.html's <title> and the web app
// manifest get the name from here too (see vite.config.ts). The binary, crates, repo and
// API keep the `video-to-tab` name.

export const APP_NAME = 'Pickpocket'
/** One plain line saying what it is (manifest description, eyebrow on the landing page). */
export const TAGLINE = 'YouTube guitar lesson to tab sheet'

// The mark: an eye across the strings, reading the frets. Drawn on a 32×32 grid; the
// favicon and app icons in ui/public are the same shapes.
export const EYE = 'M1 16C5.5 7 26.5 7 31 16 26.5 25 5.5 25 1 16z'
export const EYE_STRINGS = [11.8, 20.2]
export const PUPIL = { cx: 16, cy: 16, r: 6.2 }
export const GLINT = { cx: 18.3, cy: 13.7, r: 1.3 }
