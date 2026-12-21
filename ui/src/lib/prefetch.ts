// Prefetching: start loading a song (its detail and first sheet pages) before it's
// opened, so the song page shows at once. Fetched on hover / focus / touch of a library
// card, and for the first songs of the library while the browser is idle.

import { api, file, type SongDetail } from './api'

/** How long a prefetched song stays usable (it may change: edits, re-processing). */
const TTL = 60_000
/** Sheet pages warmed per song (the rest load as you scroll). */
const PAGES = 2

const cache = new Map<string, { at: number; song: Promise<SongDetail> }>()

/** Cache key of a song's sheet images: changes whenever the sheet is rebuilt. */
export function sheetKey(song: Pick<SongDetail, 'typst' | 'preview'>): number {
  let h = 5381
  const s = song.typst + song.preview.join()
  for (let i = 0; i < s.length; i++) h = ((h * 33) ^ s.charCodeAt(i)) >>> 0
  return h || 1
}

/** Warm the browser cache with images (decoded off the main thread). */
function warm(urls: string[]) {
  for (const u of urls) {
    const img = new Image()
    img.decoding = 'async'
    img.src = u
  }
}

/** Start loading a song if it isn't already (cheap to call repeatedly). */
export function prefetchSong(id: string): Promise<SongDetail> {
  const hit = cache.get(id)
  if (hit && Date.now() - hit.at < TTL) return hit.song
  const song = api.song(id)
  cache.set(id, { at: Date.now(), song })
  song.then(
    (s) => warm(s.preview.slice(0, PAGES).map((p) => file(id, p, sheetKey(s)))),
    () => cache.delete(id),
  )
  return song
}

/** The song, from the prefetch if there is a fresh one (used once: later visits refetch). */
export function takeSong(id: string): Promise<SongDetail> {
  const hit = cache.get(id)
  cache.delete(id)
  return hit && Date.now() - hit.at < TTL ? hit.song : api.song(id)
}

/** Forget a song (after it was edited or re-processed). */
export function dropSong(id: string) {
  cache.delete(id)
}

const idle = (f: () => void) =>
  'requestIdleCallback' in window ? requestIdleCallback(f, { timeout: 3000 }) : setTimeout(f, 300)

/** Prefetch these songs one after the other, only while the browser is idle. */
export function prefetchWhenIdle(ids: string[]) {
  const next = (i: number) => {
    if (i >= ids.length) return
    idle(() => {
      prefetchSong(ids[i]).finally(() => next(i + 1))
    })
  }
  next(0)
}

/** Open the connections the song page needs (YouTube embed and thumbnails). */
export function preconnect() {
  for (const href of ['https://www.youtube-nocookie.com', 'https://i.ytimg.com']) {
    const l = document.createElement('link')
    l.rel = 'preconnect'
    l.href = href
    document.head.append(l)
  }
}
